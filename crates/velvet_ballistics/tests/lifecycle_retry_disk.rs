//! VB-093 / VB-094: vary action attempts independently of run attempt two.
#![forbid(unsafe_code)]
#![cfg(not(miri))]

#[macro_use]
#[path = "support/test_assertions.rs"]
mod test_assertions;
#[path = "support/journal_guard.rs"]
mod journal_guard;

use vb_core::errors::CoreError;
use vb_core::ids::{ActionId, RunId, SlotIdx, StepIdx, WorkflowDigest};
use vb_storage::{EventSeq, FjallJournal, JournalEvent as E};
use velvet_ballistics::lifecycle::{cancel, current_attempt, resume, retry, run_is_over};

type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;
// Below, equal to, above, and at the upper bound relative to the run attempt.
const ACTION_ATTEMPTS: [u16; 4] = [1, 2, 3, u16::MAX];

fn retried(run: RunId, attempt: u16) -> TestResult<(tempfile::TempDir, FjallJournal)> {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/retry-disk");
    std::fs::create_dir_all(&root)?;
    let dir = tempfile::tempdir_in(root)?;
    let journal = FjallJournal::open(dir.path(), None)?;
    journal.append_strict_batch(&[
        E::RunAccepted {
            run,
            seq: EventSeq::ZERO,
            workflow: WorkflowDigest::from_bytes([42; 32]),
        },
        E::RunFailedEvent {
            run,
            seq: EventSeq::new(1),
            attempt: 1,
        },
    ])?;
    retry(run, &journal)?;
    let step = StepIdx::ZERO;
    let action = ActionId::new(9);
    journal.append_strict_batch(&[
        E::StepStarted {
            run,
            seq: EventSeq::new(3),
            step,
            attempt: 2,
        },
        E::ActionScheduled {
            run,
            seq: EventSeq::new(4),
            step,
            action,
            attempt,
        },
        E::ActionCompletedEvent {
            run,
            seq: EventSeq::new(5),
            step,
            action,
            attempt,
        },
    ])?;
    Ok((dir, journal))
}

#[test]
fn vb093_terminal_retry_survives_cancel_on_disk() -> TestResult {
    let _guard = journal_guard::acquire()?;
    let run = RunId::new(93);
    for attempt in ACTION_ATTEMPTS {
        for failed in [false, true] {
            let (dir, journal) = retried(run, attempt)?;
            let seq = EventSeq::new(6);
            if failed {
                journal.append_strict_batch(&[
                    E::RunFailedEvent {
                        run,
                        seq,
                        attempt: 2,
                    },
                    E::RetryCheckpoint {
                        run,
                        seq: EventSeq::new(7),
                        attempt: 3,
                        step: StepIdx::ZERO,
                        payload_digest: [0; 32],
                        payload: Vec::new(),
                    },
                ])?;
            } else {
                journal.append_strict(&E::RunFinished {
                    run,
                    seq,
                    attempt: 2,
                    result: SlotIdx::ZERO,
                })?;
            }
            let before = journal.events_for_run_full(run)?;
            drop(journal);
            let reopened = FjallJournal::open(dir.path(), None)?;
            let rows = reopened.lifecycle_events(run)?;
            check_assert_eq!(
                current_attempt(&rows),
                2,
                "action {attempt}, failed {failed}"
            );
            check_condition!(run_is_over(&rows), "action {attempt}, failed {failed}");
            let result = cancel(run, &reopened);
            check_condition!(
                matches!(
                    (failed, &result),
                    (
                        true,
                        Err(CoreError::LifecycleInvalidTransition {
                            command: Some("cancel"),
                            ..
                        })
                    ) | (
                        false,
                        Err(CoreError::LifecycleStaleRequest {
                            command: Some("cancel"),
                            ..
                        })
                    )
                ),
                "{result:?}"
            );
            drop(reopened);
            check_assert_eq!(
                FjallJournal::open(dir.path(), None)?.events_for_run_full(run)?,
                before
            );
        }
    }
    Ok(())
}

#[test]
fn vb094_resume_cannot_consume_retried_ask_or_undo_cancel() -> TestResult {
    let _guard = journal_guard::acquire()?;
    let run = RunId::new(94);
    for attempt in ACTION_ATTEMPTS {
        let (dir, journal) = retried(run, attempt)?;
        journal.append_strict(&E::AskScheduledEvent {
            run,
            seq: EventSeq::new(6),
            step: StepIdx::new(1),
            attempt: 2,
        })?;
        let mut expected = journal.events_for_run_full(run)?;
        drop(journal);
        let pending = FjallJournal::open(dir.path(), None)?;
        check_condition!(!run_is_over(&pending.lifecycle_events(run)?));
        let result = resume(run, &pending);
        check_condition!(
            matches!(&result, Err(CoreError::LifecycleInvalidTransition {
            command: Some("resume"), bead_id: Some(id), context, ..
        }) if *id == run && context.contains("WaitingAnswer")),
            "{result:?}"
        );
        drop(pending);
        let active = FjallJournal::open(dir.path(), None)?;
        check_assert_eq!(active.events_for_run_full(run)?, expected);
        cancel(run, &active)?;
        expected.push(E::RunCancelled {
            run,
            seq: EventSeq::new(7),
            attempt: 2,
            reason: None,
        });
        drop(active);
        let cancelled = FjallJournal::open(dir.path(), None)?;
        check_assert_eq!(cancelled.events_for_run_full(run)?, expected);
        check_condition!(run_is_over(&cancelled.lifecycle_events(run)?));
        let result = resume(run, &cancelled);
        check_condition!(
            matches!(&result, Err(CoreError::LifecycleStaleRequest {
            command: Some("resume"), bead_id: Some(id), context, ..
        }) if *id == run && context.contains("cancelled")),
            "{result:?}"
        );
        drop(cancelled);
        check_assert_eq!(
            FjallJournal::open(dir.path(), None)?.events_for_run_full(run)?,
            expected
        );
    }
    Ok(())
}
