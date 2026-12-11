use super::super::replay_events_with_schedule_requirement;
use crate::recovery::types::{ActionReplayTracker, RecoveryError, RecoveryResult};
use crate::{EventSeq, FjallJournal, JournalEvent};
use vb_core::{ActionId, RunId, StepIdx, WorkflowDigest};

/// Loads a snapshot from the journal.
///
/// Translates the journal result into a typed recovery error:
/// - `Ok(Some(snapshot))` → snapshot returned.
/// - `Ok(None)` (no record in keyspace) → `RecoveryError::MissingSnapshot`
///   so callers can pick snapshot-plus-tail recovery or full-journal
///   recovery without conflating "absent" with "unreadable".
/// - `Err(JournalError::PostcardDecodeFailed(_))` (record present but
///   envelope / payload bytes undecodable) → `RecoveryError::CorruptSnapshot`.
/// - any other journal error → `RecoveryError::Journal(other)`.
pub fn load_snapshot(
    journal: &FjallJournal,
    run: RunId,
    seq: EventSeq,
) -> RecoveryResult<crate::recovery::types::RunSnapshot> {
    match journal.snapshot(run, seq) {
        Ok(Some(snapshot)) => Ok(snapshot),
        Ok(None) => Err(RecoveryError::MissingSnapshot { run, seq }),
        Err(crate::JournalError::PostcardDecodeFailed(_)) => {
            Err(RecoveryError::CorruptSnapshot { run, seq })
        }
        Err(other) => Err(RecoveryError::Journal(other)),
    }
}

/// Replays from a snapshot plus tail events.
/// The snapshot provides the base state, and tail events are replayed on top.
pub fn recover_snapshot_plus_tail(
    snapshot: &crate::recovery::types::RunSnapshot,
    tail_events: &[JournalEvent],
    tracker: &mut ActionReplayTracker,
    expected_action_abi_digests: &[(ActionId, WorkflowDigest)],
) -> RecoveryResult<Vec<JournalEvent>> {
    let snapshot_seq = snapshot.seq;
    for event in tail_events {
        if event.run_id() != snapshot.run {
            return Err(RecoveryError::ReplayDivergence {
                step: StepIdx::ZERO,
                detail: format!(
                    "tail event run_id mismatch: expected {:?}, found {:?}",
                    snapshot.run,
                    event.run_id()
                ),
            });
        }
        if event.seq() <= snapshot_seq {
            return Err(RecoveryError::ReplayDivergence {
                step: StepIdx::ZERO,
                detail: format!(
                    "tail event seq {} is not after snapshot seq {}",
                    event.seq().get(),
                    snapshot_seq.get()
                ),
            });
        }
    }
    if let Some(first) = tail_events.first() {
        let expected_first =
            snapshot_seq
                .get()
                .checked_add(1)
                .ok_or_else(|| RecoveryError::ReplayDivergence {
                    step: StepIdx::ZERO,
                    detail: format!(
                        "snapshot seq {} overflows before tail event seq {}",
                        snapshot_seq.get(),
                        first.seq().get()
                    ),
                })?;
        if first.seq().get() != expected_first {
            return Err(RecoveryError::ReplayDivergence {
                step: StepIdx::ZERO,
                detail: format!(
                    "tail event seq {} is not contiguous with snapshot seq {} (gap detected)",
                    first.seq().get(),
                    snapshot_seq.get()
                ),
            });
        }
    }
    replay_events_with_schedule_requirement(
        tail_events,
        tracker,
        false,
        expected_action_abi_digests,
    )
}
