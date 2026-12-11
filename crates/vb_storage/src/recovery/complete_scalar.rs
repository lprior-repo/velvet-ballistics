//! Complete bound scalar traces replay actual activations, including repeated Ask boundaries.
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
mod steps;

pub use driver::OwnedCollectReplaySnapshot;

/// Which durable-trace contract the driver is validating.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TraceReplayMode {
    /// Scalar-only trace; no runtime arena allocation is permitted.
    Scalar,
    /// Deterministic owned-arena trace (ForEach/Reduce/Together/Repeat/Collect);
    /// the supplied value-store checkpoint is the exact arena the live run
    /// started from.
    OwnedArena,
}

/// Inputs and mode for [`driver::replay_with_inputs`].
pub(crate) struct TraceReplayInput<'a> {
    pub(crate) initial_inputs: &'a [(SlotIdx, SlotValue, Taint)],
    pub(crate) store_checkpoint: Option<&'a vb_core::value_store::ValueStoreCheckpointV1>,
    pub(crate) mode: TraceReplayMode,
}

/// A complete artifact-guided replay; no caller can construct its live frame.
/// This proves trace completeness, not host authorization: cold activation must
/// still validate the accepted artifact, capabilities and retained input receipt.
pub struct CompleteScalarReplay {
    frame: RunFrame,
    seed: RecoveryFrameSeedProduct,
}

impl CompleteScalarReplay {
    /// Existing typed recovery classification for this replay.
    pub fn seed(&self) -> &RecoveryFrameSeedProduct {
        &self.seed
    }
    /// Actual replayed execution count, state and values, rather than a zero-count frame.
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

/// Returns a proof only for the bounded scalar contract; legacy/ineligible traces
/// retain the existing replay path. Eligible but incomplete traces are rejected.
pub fn replay_complete_scalar(
    events: &[E],
    plan: &CompiledWorkflow,
) -> RecoveryResult<Option<CompleteScalarReplay>> {
    if !eligible(events, plan)? {
        return Ok(None);
    }
    let frame = driver::replay(events, plan)?;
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
    Ok(Some(CompleteScalarReplay { frame, seed }))
}

fn eligible(events: &[E], plan: &CompiledWorkflow) -> RecoveryResult<bool> {
    if !plan.input_slots().is_empty()
        || !events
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
    let empty = crate::inputs::compute_input_digest(&[])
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
        } => *input == empty,
        _ => false,
    });
    if !bound {
        return Ok(false);
    }
    let mut repeated = false;
    let mut actions = false;
    for raw in 0..plan.node_count() {
        let node = plan
            .node(StepIdx::new(raw))
            .ok_or_else(|| invalid(StepIdx::new(raw), "compiled node missing"))?;
        if node.routing.error.error_slot().is_some() {
            return Ok(false);
        }
        match node.kind {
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
    // Composite values require retained arena/checkpoint authority, never this scalar path.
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
    if (repeated || actions)
        && events
            .iter()
            .any(|event| event.attempt().is_some_and(|attempt| attempt != 1))
    {
        return Err(invalid(plan.entry(), "unproven bound run attempt"));
    }
    Ok(repeated || actions)
}
