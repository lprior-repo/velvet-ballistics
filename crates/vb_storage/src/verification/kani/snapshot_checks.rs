#![forbid(unsafe_code)]

// Compile the private production checks directly for downstream Kani callers.
// Return their observations without exposing private violation types in the API.
#[path = "../../recovery/hydrate/preconditions.rs"]
pub mod inputs;

use crate::EventSeq;
use inputs::SnapshotRecoveryInputViolation;
use vb_core::RunId;

pub fn owner(
    stored: RunId,
    seq: EventSeq,
    requested: RunId,
) -> Result<(), Option<(RunId, RunId, EventSeq)>> {
    inputs::validate_snapshot_metadata(stored, seq, requested).map_err(|problem| match problem {
        SnapshotRecoveryInputViolation::SnapshotRunMismatch {
            expected_run,
            snapshot_run,
            snapshot_seq,
        } => Some((expected_run, snapshot_run, snapshot_seq)),
        _ => None,
    })
}

pub fn evidence(
    tail_empty: bool,
    slots_empty: bool,
    taint_empty: bool,
    requested: RunId,
) -> Result<(), Option<RunId>> {
    inputs::validate_recovery_data_present(tail_empty, slots_empty, taint_empty, requested).map_err(
        |problem| match problem {
            SnapshotRecoveryInputViolation::NoRecoveryData { run } => Some(run),
            _ => None,
        },
    )
}
