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
mod retry_rows;
mod scalar_need;
#[cfg(test)]
mod scalar_need_tests;
mod steps;

pub use driver::{OwnedCollectReplaySnapshot, ReplayImage, RetryRewindPoint, RunReplay};
pub use retained::replay_scalar_success_with_inputs;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TraceReplayMode {
    Scalar,
    OwnedArena,
}

pub(crate) struct TraceReplayInput<'a> {
    pub(crate) initial_inputs: &'a [(SlotIdx, SlotValue, Taint)],
    pub(crate) store_checkpoint: Option<&'a vb_core::value_store::ValueStoreCheckpointV1>,
    /// One for each retry checkpoint that a later attempt starts from.
    pub(crate) rewind_points: &'a [RetryRewindPoint],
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

/// How far recovery depends on engine replay for one history.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ReplayNeed {
    /// The summary path recovers this history.
    None,
    /// The summary path recovers it too, but only replay keeps the executed
    /// count. A history replay refuses stays on the summary path.
    CountOnly,
    /// Only replay recovers the program counter. A refusal is an error.
    Required,
}

pub fn replay_complete_scalar(
    events: &[E],
    plan: &CompiledWorkflow,
) -> RecoveryResult<Option<CompleteScalarReplay>> {
    if !plan.input_slots().is_empty() {
        return Ok(None);
    }
    let need = replay_need(events, plan, &[])?;
    if need == ReplayNeed::None {
        return Ok(None);
    }
    let replayed = driver::replay(events, plan).and_then(|frame| completed(events, plan, frame));
    if need == ReplayNeed::CountOnly {
        return Ok(replayed.ok());
    }
    replayed.map(Some)
}

fn completed(
    events: &[E],
    plan: &CompiledWorkflow,
    frame: RunFrame,
) -> RecoveryResult<CompleteScalarReplay> {
    let summary = super::replay::summary::apply::summarize_with_workflow(events, plan)?.summary();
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

fn replay_need(
    events: &[E],
    plan: &CompiledWorkflow,
    inputs: &[(SlotIdx, SlotValue)],
) -> RecoveryResult<ReplayNeed> {
    if !events
        .iter()
        .any(|event| matches!(event, E::StepStarted { .. }))
    {
        return Ok(ReplayNeed::None);
    }
    if events.iter().any(|event| {
        matches!(
            event,
            E::RetryCheckpoint { .. } | E::RetryTimerScheduled { .. }
        )
    }) {
        return Ok(ReplayNeed::None);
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
        return Ok(ReplayNeed::None);
    }
    let mut repeated = false;
    let mut actions = false;
    let mut handled_action = false;
    let mut waits = false;
    let mut asks = false;
    let mut timed_asks = false;
    for raw in 0..plan.node_count() {
        let node = plan
            .node(StepIdx::new(raw))
            .ok_or_else(|| invalid(StepIdx::new(raw), "compiled node missing"))?;
        if node.routing.error.error_slot().is_some() {
            return Ok(ReplayNeed::None);
        }
        match node.kind {
            // A resolved wait advances along routing.next without a StepSucceeded
            // row. Replay the pair to recover the PC and charge the step once.
            K::WaitUntil { .. } => waits = true,
            K::RepeatStart { .. }
            | K::RepeatAttempt { .. }
            | K::RepeatCheck { .. }
            | K::RepeatFinish { .. } => repeated = true,
            K::Do { .. } if node.retry.is_none() => {
                actions = true;
                handled_action |= node.routing.error.handler().is_some();
            }
            K::Nop
            | K::SetConst { .. }
            | K::Copy { .. }
            | K::EvalExpr { .. }
            | K::Finish { .. }
            | K::Jump { .. }
            | K::Choose { .. }
            | K::ChooseSlot { .. } => {}
            // A pending ask has charged its step. Replay it so the frame keeps
            // that charge; the summary path would restart the count at zero.
            K::AskResume { .. }
            | K::Ask {
                timeout_slot: vb_core::workflow::Deadline::Unset,
                ..
            } => asks = true,
            K::Ask { .. } => timed_asks = true,
            _ => return Ok(ReplayNeed::None),
        }
    }
    if handled_action && !action_complete::success_after_dispatch(events) {
        return Ok(ReplayNeed::None);
    }
    // A tick budget can stop execution before the first wait.
    let success_cut = ends_after_success(events);
    let receipt = waits && !success_cut && has_replayable_wait(events, plan);
    if !scalar_need::wait_permits(waits, success_cut, receipt) {
        return Ok(ReplayNeed::None);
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
                return Ok(ReplayNeed::None);
            }
        }
    }
    // Keep the attempt scan lazy on summary-only histories.
    let first = !(repeated && actions)
        && (asks || timed_asks || repeated || actions || waits || success_cut)
        && events
            .iter()
            .all(|event| event.attempt().is_none_or(|attempt| attempt == 1));
    match scalar_need::select_replay(
        repeated,
        actions,
        waits,
        success_cut,
        asks,
        timed_asks,
        first,
    ) {
        scalar_need::Decision::Summary => Ok(ReplayNeed::None),
        scalar_need::Decision::CountOnly => Ok(ReplayNeed::CountOnly),
        scalar_need::Decision::Required => Ok(ReplayNeed::Required),
        scalar_need::Decision::UnprovenAttempt => {
            Err(invalid(plan.entry(), "unproven bound run attempt"))
        }
    }
}

fn ends_after_success(events: &[E]) -> bool {
    let last = events.iter().rev().find(|event| !keeps_position(event));
    matches!(last, Some(E::StepSucceeded { .. }))
}

/// Rows that leave the run where it stood.
pub const fn keeps_position(event: &E) -> bool {
    matches!(
        event,
        E::RunResumed { .. }
            | E::GateOpenedEvent { .. }
            | E::GateDecisionEvent { .. }
            | E::GateOpenedBoundEvent { .. }
            | E::GateDecisionBoundEvent { .. }
    )
}

fn has_replayable_wait(events: &[E], plan: &CompiledWorkflow) -> bool {
    let terminated = matches!(
        events.last(),
        Some(E::RunCancelled { .. } | E::RunKilled { .. } | E::RunFailedEvent { .. })
    );
    let evidence = !terminated
        && events.iter().any(|event| match event {
            E::WaitScheduledEvent { .. } | E::WaitResolvedEvent { .. } => true,
            E::StepStarted { step, .. } => matches!(
                plan.node(*step).map(|node| &node.kind),
                Some(K::WaitUntil { .. })
            ),
            _ => false,
        });
    scalar_need::wait_evidence(terminated, evidence)
}
