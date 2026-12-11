#![forbid(unsafe_code)]

use super::preconditions::{
    SnapshotRecoveryInputViolation, TailEventMetadata, validate_recovery_data_present,
    validate_snapshot_metadata, validate_tail_run_metadata, validate_tail_seq_after_snapshot,
};

use crate::JournalEvent;
use crate::recovery::types::{RecoveryError, RecoveryResult, RunSnapshot};
use vb_core::RunId;

pub(crate) fn validate_snapshot_recovery_inputs(
    snapshot: &RunSnapshot,
    tail_events: &[JournalEvent],
    run_id: RunId,
) -> RecoveryResult<()> {
    validate_snapshot_metadata(snapshot.run, snapshot.seq, run_id)
        .map_err(snapshot_input_violation_to_error)?;
    validate_tail_events_match_run(tail_events, run_id)?;
    validate_tail_events_after_snapshot(tail_events, snapshot)?;
    validate_recovery_data_present(
        tail_events.is_empty(),
        snapshot.slots.is_empty(),
        snapshot.taint.is_empty(),
        run_id,
    )
    .map_err(snapshot_input_violation_to_error)
}

fn validate_tail_events_match_run(
    tail_events: &[JournalEvent],
    run_id: RunId,
) -> RecoveryResult<()> {
    for event in tail_events {
        validate_tail_run_metadata(TailEventMetadata::from_event(event), run_id)
            .map_err(snapshot_input_violation_to_error)?;
    }
    Ok(())
}

fn validate_tail_events_after_snapshot(
    tail_events: &[JournalEvent],
    snapshot: &RunSnapshot,
) -> RecoveryResult<()> {
    // Contiguity gate: tail events must form an unbroken, strictly increasing
    // sequence starting at snapshot.seq + 1 without reaching EventSeq::MAX.
    let mut prev_seq = snapshot.seq;
    for event in tail_events {
        validate_tail_seq_after_snapshot(TailEventMetadata::from_event(event), snapshot.seq)
            .map_err(snapshot_input_violation_to_error)?;
        let actual_seq = event.seq();
        let expected = prev_seq
            .get()
            .checked_add(1)
            .filter(|&next| next < crate::EventSeq::MAX.get())
            .ok_or(SnapshotRecoveryInputViolation::TailSeqGap {
                snapshot_seq: prev_seq,
                actual_seq,
            })
            .map_err(snapshot_input_violation_to_error)?;
        if actual_seq.get() != expected {
            return Err(snapshot_input_violation_to_error(
                SnapshotRecoveryInputViolation::TailSeqGap {
                    snapshot_seq: prev_seq,
                    actual_seq,
                },
            ));
        }
        prev_seq = actual_seq;
    }
    Ok(())
}

fn snapshot_input_violation_to_error(violation: SnapshotRecoveryInputViolation) -> RecoveryError {
    match violation {
        SnapshotRecoveryInputViolation::SnapshotRunMismatch {
            expected_run,
            snapshot_seq,
            ..
        } => RecoveryError::CorruptSnapshot {
            run: expected_run,
            seq: snapshot_seq,
        },
        SnapshotRecoveryInputViolation::TailRunMismatch { expected, actual } => {
            RecoveryError::ReplayDivergence {
                step: vb_core::StepIdx::ZERO,
                detail: format!(
                    "tail event run_id mismatch: expected {expected:?}, found {actual:?}"
                ),
            }
        }
        SnapshotRecoveryInputViolation::TailSeqNotAfterSnapshot {
            snapshot_seq,
            actual_seq,
        } => RecoveryError::ReplayDivergence {
            step: vb_core::StepIdx::ZERO,
            detail: format!(
                "tail event seq {} is not after snapshot seq {}",
                actual_seq.get(),
                snapshot_seq.get()
            ),
        },
        SnapshotRecoveryInputViolation::TailSeqGap {
            snapshot_seq,
            actual_seq,
        } => RecoveryError::ReplayDivergence {
            step: vb_core::StepIdx::ZERO,
            detail: format!(
                "tail event seq {} is not contiguous with snapshot seq {} (gap detected)",
                actual_seq.get(),
                snapshot_seq.get()
            ),
        },
        SnapshotRecoveryInputViolation::NoRecoveryData { run } => {
            RecoveryError::NoRecoveryData { run }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::validate_snapshot_recovery_inputs;
    use crate::recovery::types::{RecoveryError, RunSnapshot};
    use crate::{EventSeq, JournalEvent};
    use vb_core::{RunId, StepIdx, WorkflowDigest};

    fn empty_snapshot(run: RunId, seq: EventSeq) -> RunSnapshot {
        RunSnapshot {
            run,
            seq,
            workflow: WorkflowDigest::from_bytes([1; 32]),
            slots: Vec::new(),
            taint: Vec::new(),
        }
    }

    fn step_started(run: RunId, seq: EventSeq) -> JournalEvent {
        JournalEvent::StepStarted {
            run,
            seq,
            step: StepIdx::ZERO,
            attempt: 1,
        }
    }

    #[test]
    fn validate_snapshot_tail_rejects_intra_tail_gap_duplicate_out_of_order_and_sentinel()
    -> Result<(), String> {
        let run = RunId::new(201);
        let snapshot = empty_snapshot(run, EventSeq::new(5));

        let gap = [
            step_started(run, EventSeq::new(6)),
            step_started(run, EventSeq::new(8)),
        ];
        let dup = [
            step_started(run, EventSeq::new(6)),
            step_started(run, EventSeq::new(6)),
        ];
        let ooo = [
            step_started(run, EventSeq::new(6)),
            step_started(run, EventSeq::new(8)),
            step_started(run, EventSeq::new(7)),
        ];
        let cases: [&[JournalEvent]; 3] = [&gap, &dup, &ooo];
        for tail in cases {
            let result = validate_snapshot_recovery_inputs(&snapshot, tail, run);
            if !matches!(result, Err(RecoveryError::ReplayDivergence { .. })) {
                return Err(format!("expected ReplayDivergence, got {result:?}"));
            }
        }

        let sentinel_snapshot =
            empty_snapshot(run, EventSeq::new(EventSeq::MAX.get().saturating_sub(1)));
        let sentinel_tail = [step_started(run, EventSeq::MAX)];
        let sentinel_res =
            validate_snapshot_recovery_inputs(&sentinel_snapshot, &sentinel_tail, run);
        if !matches!(sentinel_res, Err(RecoveryError::ReplayDivergence { .. })) {
            return Err(format!(
                "expected ReplayDivergence for EventSeq::MAX tail, got {sentinel_res:?}"
            ));
        }

        Ok(())
    }
}
