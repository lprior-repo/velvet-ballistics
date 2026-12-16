use super::{
    RecoveredPendingAction, RecoveredSlotEntry, RecoveredStepEntry, RecoveredStepState as S,
    RecoveryError, RecoveryFrameSeed, RecoveryFrameSeedProduct, RecoveryResult,
    UnsupportedRecoveryState,
};
use crate::{JournalEvent as E, RunInputBinding, RunPolicyPin};
use vb_core::{
    CompiledNodeKind as K, CompiledWorkflow, RunFrame, SlotIdx, SlotValue, StepIdx, StepState,
    Taint,
};

mod action_complete;
mod action_wait;
mod capture;
pub(crate) mod driver;
mod retained;
mod steps;

pub use driver::OwnedCollectReplaySnapshot;
pub use retained::replay_scalar_success_with_inputs;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TraceReplayMode {
    Scalar,
    OwnedArena,
}

pub(crate) struct TraceReplayInput<'a> {
    pub(crate) initial_inputs: &'a [(SlotIdx, SlotValue, Taint)],
    pub(crate) store_checkpoint: Option<&'a vb_core::value_store::ValueStoreCheckpointV1>,
    pub(crate) mode: TraceReplayMode,
}

pub struct CompleteScalarReplay {
    frame: RunFrame,
    seed: RecoveryFrameSeedProduct,
}

impl CompleteScalarReplay {
    pub fn seed(&self) -> &RecoveryFrameSeedProduct {
        &self.seed
    }
    pub fn into_frame(self) -> RunFrame {
        self.frame
    }
}

pub(super) fn invalid(step: StepIdx, reason: impl Into<String>) -> RecoveryError {
    RecoveryError::ReplayDivergence {
        step,
        detail: reason.into(),
    }
}

pub fn replay_complete_scalar(
    events: &[E],
    plan: &CompiledWorkflow,
) -> RecoveryResult<Option<CompleteScalarReplay>> {
    if !plan.input_slots().is_empty() || !eligible(events, plan, &[])? {
        return Ok(None);
    }
    let frame = driver::replay(events, plan)?;
    completed(events, plan, frame).map(Some)
}

fn completed(
    events: &[E],
    plan: &CompiledWorkflow,
    frame: RunFrame,
) -> RecoveryResult<CompleteScalarReplay> {
    let summary = super::replay::summarize_recovery_events(events)?.summary();
    let mut steps = Vec::new();
    let mut pending_actions = Vec::new();
    for raw in 0..plan.node_count() {
        let step = StepIdx::new(raw);
        let state = match frame
            .step_state(step)
            .map_err(|e| invalid(step, e.to_string()))?
        {
            StepState::Pending => continue,
            StepState::Running => {
                if let Some(K::Do { action, .. }) = plan.node(step).map(|node| &node.kind) {
                    pending_actions.push(RecoveredPendingAction {
                        action: *action,
                        step,
                    });
                }
                S::Running
            }
            StepState::Succeeded => S::Succeeded,
            StepState::Failed => S::Failed,
            StepState::Asking => S::Asking,
            StepState::Waiting => S::Waiting,
            _ => return Err(invalid(step, "unknown scalar replay state")),
        };
        steps.push(RecoveredStepEntry { step, state });
    }
    let slots = frame
        .initialized_slots()
        .map_err(|e| invalid(frame.pc(), e.to_string()))?
        .into_iter()
        .map(|(slot, value, taint)| RecoveredSlotEntry { slot, value, taint })
        .collect();
    let seed = RecoveryFrameSeedProduct::from_seed(RecoveryFrameSeed {
        summary,
        first_step: plan.entry(),
        step_count: plan.node_count(),
        slot_count: plan.slot_count(),
        pc: frame.pc(),
        steps,
        slots,
        pending_actions,
        unsupported: UnsupportedRecoveryState::SUPPORTED,
    });
    Ok(CompleteScalarReplay { frame, seed })
}

fn eligible(
    events: &[E],
    plan: &CompiledWorkflow,
    inputs: &[(SlotIdx, SlotValue)],
) -> RecoveryResult<bool> {
    if !events
        .iter()
        .any(|event| matches!(event, E::StepStarted { .. }))
    {
        return Ok(false);
    }
    if events.iter().any(|event| {
        matches!(
            event,
            E::RetryCheckpoint { .. } | E::RetryTimerScheduled { .. }
        )
    }) {
        return Ok(false);
    }
    let digest = crate::inputs::compute_input_digest(inputs)
        .map_err(|e| invalid(plan.entry(), e.to_string()))?;
    let bound = events.iter().any(|event| match event {
        E::RunAdmission {
            input_digest: RunInputBinding::Digest(input),
            policy_pin: RunPolicyPin::Pinned(_),
            ..
        }
        | E::RunAdmissionBudget {
            input_digest: RunInputBinding::Digest(input),
            policy_pin: RunPolicyPin::Pinned(_),
            ..
        } => *input == digest,
        _ => false,
    });
    if !bound {
        if !inputs.is_empty() {
            return Err(invalid(plan.entry(), "scalar input binding mismatch"));
        }
        return Ok(false);
    }
    let mut repeated = false;
    let mut actions = false;
    let mut waits = false;
    for raw in 0..plan.node_count() {
        let node = plan
            .node(StepIdx::new(raw))
            .ok_or_else(|| invalid(StepIdx::new(raw), "compiled node missing"))?;
        if node.routing.error.error_slot().is_some() {
            return Ok(false);
        }
        match node.kind {
            // A resolved wait advances along routing.next without a StepSucceeded
            // row. Replay the pair to recover the PC and charge the step once.
            K::WaitUntil { .. } => waits = true,
            K::RepeatStart { .. }
            | K::RepeatAttempt { .. }
            | K::RepeatCheck { .. }
            | K::RepeatFinish { .. } => repeated = true,
            K::Do { .. } if node.retry.is_none() && node.routing.error.handler().is_none() => {
                actions = true;
            }
            K::Nop
            | K::SetConst { .. }
            | K::Copy { .. }
            | K::EvalExpr { .. }
            | K::Finish { .. }
            | K::Jump { .. }
            | K::Choose { .. }
            | K::ChooseSlot { .. }
            | K::AskResume { .. }
            | K::Ask {
                timeout_slot: vb_core::workflow::Deadline::Unset,
                ..
            } => {}
            _ => return Ok(false),
        }
    }
    // A tick budget can stop execution before the first wait. A later gate
    // or resume marker does not tell us which edge the completed step took.
    // Replay the receipts against the plan to recover that edge and charge.
    let success_cut = ends_after_success(events);
    if waits && !success_cut && !has_replayable_wait(events, plan) {
        return Ok(false);
    }
    for event in events {
        if let E::SlotWrittenEvent {
            value: Some(bytes), ..
        } = event
        {
            let value: SlotValue = crate::recovery::hydrate_support::decode_postcard_exact(bytes)
                .map_err(|_| invalid(plan.entry(), "invalid scalar capture"))?;
            if matches!(
                value,
                SlotValue::List(_) | SlotValue::Object(_) | SlotValue::Blob(_)
            ) {
                return Ok(false);
            }
        }
    }
    if repeated && actions {
        return Ok(false);
    }
    let needs_replay = repeated || actions || waits || success_cut;
    if needs_replay
        && events
            .iter()
            .any(|event| event.attempt().is_some_and(|attempt| attempt != 1))
    {
        return Err(invalid(plan.entry(), "unproven bound run attempt"));
    }
    Ok(needs_replay)
}

fn ends_after_success(events: &[E]) -> bool {
    for event in events.iter().rev() {
        match event {
            E::RunResumed { .. }
            | E::GateOpenedEvent { .. }
            | E::GateDecisionEvent { .. }
            | E::GateOpenedBoundEvent { .. }
            | E::GateDecisionBoundEvent { .. } => continue,
            E::StepSucceeded { .. } => return true,
            _ => return false,
        }
    }
    false
}

fn has_replayable_wait(events: &[E], plan: &CompiledWorkflow) -> bool {
    if matches!(
        events.last(),
        Some(E::RunCancelled { .. } | E::RunKilled { .. } | E::RunFailedEvent { .. })
    ) {
        return false;
    }
    events.iter().any(|event| match event {
        E::WaitScheduledEvent { .. } | E::WaitResolvedEvent { .. } => true,
        E::StepStarted { step, .. } => matches!(
            plan.node(*step).map(|node| &node.kind),
            Some(K::WaitUntil { .. })
        ),
        _ => false,
    })
}
