#![forbid(unsafe_code)]

use vb_core::frame::StepState;
use vb_core::{CompiledWorkflow, RunFrame, StepIdx};

use super::super::owned_for_each_summary::{pending_actions, summary};
use crate::JournalEvent;
use crate::recovery::types::{
    RecoveredPendingAction, RecoveredSlotEntry, RecoveredStepEntry, RecoveredStepState,
    RecoveryError, RecoveryFrameSeed, RecoveryFrameSeedProduct, RecoveryResult,
    RecoveryRuntimeSummary, UnsupportedRecoveryState,
};

pub(super) fn seed_from_frame(
    events: &[JournalEvent],
    plan: &CompiledWorkflow,
    frame: &RunFrame,
) -> RecoveryResult<RecoveryFrameSeedProduct> {
    replayed_seed(plan, frame, summary(events), pending_actions(events))
}

/// What a replay that ended in this frame says about its run.
pub fn replayed_seed(
    plan: &CompiledWorkflow,
    frame: &RunFrame,
    summary: RecoveryRuntimeSummary,
    pending_actions: Vec<RecoveredPendingAction>,
) -> RecoveryResult<RecoveryFrameSeedProduct> {
    let steps = recovered_steps(plan, frame)?;
    let slots = recovered_slots(frame)?;
    Ok(RecoveryFrameSeedProduct::from_seed(RecoveryFrameSeed {
        summary,
        first_step: plan.entry(),
        step_count: plan.node_count(),
        slot_count: plan.slot_count(),
        pc: frame.pc(),
        steps,
        slots,
        pending_actions,
        unsupported: UnsupportedRecoveryState::SUPPORTED,
    }))
}

fn recovered_steps(
    plan: &CompiledWorkflow,
    frame: &RunFrame,
) -> RecoveryResult<Vec<RecoveredStepEntry>> {
    let recovered: RecoveryResult<Vec<Option<RecoveredStepEntry>>> = (0..plan.node_count())
        .map(|raw| recovered_step(StepIdx::new(raw), frame))
        .collect();
    Ok(recovered?.into_iter().flatten().collect())
}

fn recovered_step(step: StepIdx, frame: &RunFrame) -> RecoveryResult<Option<RecoveredStepEntry>> {
    let state = frame
        .step_state(step)
        .map_err(|error| RecoveryError::ReplayDivergence {
            step,
            detail: format!("for_each replay state: {error}"),
        })?;
    let recovered = match state {
        StepState::Pending => return Ok(None),
        StepState::Running => RecoveredStepState::Running,
        StepState::Succeeded => RecoveredStepState::Succeeded,
        StepState::Failed => RecoveredStepState::Failed,
        StepState::Waiting => RecoveredStepState::Waiting,
        StepState::Asking => RecoveredStepState::Asking,
        StepState::Skipped | StepState::Cancelled => {
            return Err(unsupported_step_state(step));
        }
        _ => return Err(unknown_step_state(step)),
    };
    Ok(Some(RecoveredStepEntry {
        step,
        state: recovered,
    }))
}

fn unsupported_step_state(step: StepIdx) -> RecoveryError {
    RecoveryError::ReplayDivergence {
        step,
        detail: String::from("unsupported for_each replay step state"),
    }
}

fn unknown_step_state(step: StepIdx) -> RecoveryError {
    RecoveryError::ReplayDivergence {
        step,
        detail: String::from("unknown for_each replay step state"),
    }
}

fn recovered_slots(frame: &RunFrame) -> RecoveryResult<Vec<RecoveredSlotEntry>> {
    frame
        .initialized_slots()
        .map_err(|error| RecoveryError::ReplayDivergence {
            step: frame.pc(),
            detail: format!("for_each replay slots: {error}"),
        })
        .map(|slots| {
            slots
                .into_iter()
                .map(|(slot, value, taint)| RecoveredSlotEntry { slot, value, taint })
                .collect()
        })
}
