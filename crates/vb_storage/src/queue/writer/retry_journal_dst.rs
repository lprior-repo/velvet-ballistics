//! Exercise the RetryJournal.tla duplicate rule through the real batch writer.
//! Each run isolates one schedule. The low three bits select the event payload.
use super::{FjallJournal, JournalError, JournalEvent, JournalWriterQueue, StorageLimits};
use crate::EventSeq;
use vb_core::{ActionId, RunId, StepIdx};

type TestResult = Result<(), Box<dyn std::error::Error>>;

#[track_caller]
fn compare<T: PartialEq + std::fmt::Debug>(actual: T, expected: T) {
    assert_eq!(actual, expected);
}

fn failure(run: RunId, seq: u64, payload: u16) -> JournalEvent {
    JournalEvent::ActionFailedEvent {
        run,
        seq: EventSeq::new(seq),
        step: StepIdx::new(1_u16.saturating_add(payload & 1)),
        action: ActionId::new(if payload & 2 == 0 { 1 } else { 2 }),
        attempt: if payload & 4 == 0 { 1 } else { 2 },
    }
}

#[test]
fn committed_duplicate_matrix_survives_faults_and_reopen() -> TestResult {
    let dir = tempfile::tempdir()?;
    let journal = FjallJournal::open(dir.path(), None)?;
    for payload in 0..8_u16 {
        let run = RunId::new(u64::from(payload).saturating_add(1));
        let first = failure(run, 0, payload);
        let second = failure(run, 1, payload);
        let queue = JournalWriterQueue::new(2, 2, StorageLimits::DEFAULT)?;
        queue.enqueue_journaled(first.clone())?;
        queue.enqueue_journaled(second.clone())?;
        journal.fail_next_batch_commit_for_test();
        compare(
            matches!(
                queue.flush_batch_durable(&journal),
                Err(JournalError::Fjall(fjall::Error::Io(_)))
            ),
            true,
        );
        compare(queue.pending_profile_counts()?.journaled, 2);
        compare(journal.events_for_run(run)?, Vec::new());
        compare(queue.flush_batch_durable(&journal)?.drained, 2);
        let expected = vec![first, second];
        for candidate in 0..8_u16 {
            for seq in 0..2 {
                let event = failure(run, seq, candidate);
                // Direct appends always reject an occupied key.
                compare(
                    matches!(journal.append_unfsynced(&event),
                    Err(JournalError::DuplicateEvent { run: r, seq: s }) if r == run && s.get() == seq),
                    true,
                );
                // Use a fresh queue so a refused head cannot mask later outcomes.
                let retry = JournalWriterQueue::new(1, 1, StorageLimits::DEFAULT)?;
                retry.enqueue_journaled(event)?;
                if candidate == payload {
                    journal.fail_next_persist_for_test();
                    compare(
                        matches!(
                            retry.flush_batch_durable(&journal),
                            Err(JournalError::StrictDurabilityFailed)
                        ),
                        true,
                    );
                    compare(retry.pending_profile_counts()?.journaled, 1);
                    compare(retry.flush_batch_durable(&journal)?.drained, 1);
                    compare(retry.pending_profile_counts()?.journaled, 0);
                } else {
                    let result = retry.flush_batch_durable(&journal);
                    if !matches!(result, Err(JournalError::DuplicateEvent { run: r, seq: s }) if r == run && s.get() == seq)
                    {
                        return Err(format!(
                            "stored={payload} candidate={candidate} seq={seq} result={result:?}"
                        )
                        .into());
                    }
                    compare(retry.pending_profile_counts()?.journaled, 1);
                }
                compare(&journal.events_for_run(run)?, &expected);
            }
        }
    }
    drop(journal);
    let reopened = FjallJournal::open(dir.path(), None)?;
    for payload in 0..8_u16 {
        let run = RunId::new(u64::from(payload).saturating_add(1));
        compare(
            reopened.events_for_run(run)?,
            vec![failure(run, 0, payload), failure(run, 1, payload)],
        );
    }
    Ok(())
}
