#![forbid(unsafe_code)]

mod accounting;
mod classify;
mod envelope;
mod from_events;
mod preconditions;
#[cfg(kani)]
#[path = "../../verification/kani/snapshot_checks.rs"]
pub mod snapshot_checks;
mod tail_kernel;
mod validate;

#[cfg(test)]
pub(crate) use accounting::apply_replay_accounting;
pub use classify::classify_snapshot_tail_cannot_resume;
pub use from_events::hydrate_run_frame_from_events;
#[cfg(test)]
pub(crate) use preconditions::{
    SnapshotRecoveryInputViolation, TailEventMetadata, validate_recovery_data_present,
    validate_snapshot_metadata, validate_tail_run_metadata, validate_tail_seq_after_snapshot,
};
pub use preconditions::{
    hydrate_dimensions_positive, hydrate_events_preconditions, hydrate_snapshot_tail_has_evidence,
    hydrate_snapshot_tail_run_matches, hydrate_snapshot_tail_seq_after_snapshot,
};

use classify::reject_if_cannot_resume;
use validate::validate_snapshot_recovery_inputs;

use crate::JournalEvent;
use crate::recovery::hydrate_support::{
    apply_tail_events, decode_snapshot_slots, derive_dimensions_from_snapshot_and_tail,
};
use crate::recovery::types::{
    ActionReplayTracker, RecoveredSlotEntry, RecoveryError, RecoveryResult, RunSnapshot,
};
use vb_core::RunId;

pub fn hydrate_run_frame(
    snapshot: &RunSnapshot,
    tail_events: &[JournalEvent],
    run_id: RunId,
) -> RecoveryResult<vb_core::RunFrame> {
    reject_owned_continuation_events(tail_events)?;
    validate_snapshot_recovery_inputs(snapshot, tail_events, run_id)?;
    reject_if_cannot_resume(snapshot, tail_events, run_id)?;
    let snapshot_slots =
        decode_snapshot_slots(&snapshot.slots, &snapshot.taint, run_id, snapshot.seq)?;
    let (step_count, slot_count, first_step) =
        derive_dimensions_from_snapshot_and_tail(snapshot, tail_events, run_id, &snapshot_slots)?;
    ensure_nonzero_step_count(step_count)?;

    let mut frame = vb_core::RunFrame::new(run_id, first_step, step_count, slot_count)
        .map_err(|_| RecoveryError::FrameDimensionOverflow { run: run_id })?;
    // A legacy snapshot carries no admitted parallel budget.
    frame.set_max_parallel_in_flight(0);
    apply_snapshot_slots(&mut frame, &snapshot_slots)?;

    let mut tracker = ActionReplayTracker::new();
    let executed = apply_tail_events(&mut frame, tail_events, &mut tracker, &[]);
    increment_executed(&mut frame, run_id, executed?)?;
    Ok(frame)
}

fn ensure_nonzero_step_count(step_count: u16) -> RecoveryResult<()> {
    if step_count == 0 {
        return Err(RecoveryError::ReplayDivergence {
            step: vb_core::StepIdx::ZERO,
            detail: "derived step_count is zero".to_owned(),
        });
    }
    Ok(())
}

fn apply_snapshot_slots(
    frame: &mut vb_core::RunFrame,
    snapshot_slots: &[RecoveredSlotEntry],
) -> RecoveryResult<()> {
    for entry in snapshot_slots {
        frame
            .write_slot_with_taint(entry.slot, entry.value, entry.taint)
            .map_err(|_| RecoveryError::ReplayDivergence {
                step: vb_core::StepIdx::ZERO,
                detail: "snapshot slot write out of bounds".to_owned(),
            })?;
    }
    Ok(())
}

fn increment_executed(
    frame: &mut vb_core::RunFrame,
    run_id: RunId,
    executed: u64,
) -> RecoveryResult<()> {
    for _ in 0..executed {
        frame
            .increment_executed()
            .map_err(|_| RecoveryError::FrameDimensionOverflow { run: run_id })?;
    }
    Ok(())
}

fn reject_owned_continuation_events(events: &[JournalEvent]) -> RecoveryResult<()> {
    for event in events {
        if matches!(event, JournalEvent::RunContinuation { .. }) {
            return Err(RecoveryError::UnsupportedFrameSeed {
                run: event.run_id(),
                reason: String::from("owned-continuation-needs-authoritative-recovery"),
            });
        }
    }
    Ok(())
}
