#[cfg(test)]
#[macro_use]
#[path = "../support/test_assertions.rs"]
mod test_assertions;

#[path = "../support/journal_guard.rs"]
mod journal_guard;

#[path = "replay_exit_codes/support.rs"]
mod support;
#[path = "replay_exit_codes/wire.rs"]
mod wire;

use std::process::{Command, Output};
use support::{Fixture, TestResult};
use vb_core::StepIdx;
use vb_storage::recovery::{ActionReplayTracker, RecoveryError, recover_full_journal};
use vb_storage::{EventSeq, FjallJournal, JournalError};

const CLEAN_TEXT: &str = "recovered 4 event(s) for run 8921\n  seq=0: RunAccepted\n  seq=1: RunAdmissionBudget run=8921\n  seq=2: CompatibilityDecisionEvent run=8921\n  seq=3: RunBudgetOriginEvent run=8921\nterminal: none\nBDD-KYYF-002 command=replay run_id=8921 evidence=.evidence/vb-kyyf/storage-replay-resume.md digest=normalized-replay events=4\n";

fn replay(fixture: &Fixture, emit: &str) -> TestResult<Output> {
    Ok(Command::new(env!("CARGO_BIN_EXE_velvet-ballistics"))
        .args(["replay", "8921", "--db"])
        .arg(&fixture.path)
        .args(["--emit", emit])
        .output()?)
}

fn assert_failure(fixture: &Fixture, code: i32, message: &str) -> TestResult {
    let before = fixture.records()?;
    for emit in ["text", "yaml", "postcard"] {
        let output = replay(fixture, emit)?;
        check_assert_eq!(output.status.code(), Some(code));
        check_condition!(output.stdout.is_empty());
        if emit == "text" {
            check_assert_eq!(String::from_utf8(output.stderr)?, format!("{message}\n"));
        } else {
            check_assert_eq!(
                wire::decode(&output.stderr, emit)?,
                serde_json::json!({
                    "success": false, "error": message
                })
            );
        }
        check_assert_eq!(fixture.records()?, before);
    }
    Ok(())
}

#[test]
fn current_issued_clean_replay_preserves_success_and_records() -> TestResult {
    let _guard = crate::journal_guard::acquire()?;
    let fixture = Fixture::new()?;
    let before = fixture.records()?;
    for emit in ["text", "yaml", "postcard"] {
        let output = replay(&fixture, emit)?;
        check_assert_eq!(output.status.code(), Some(0));
        check_condition!(output.stderr.is_empty());
        if emit == "text" {
            check_assert_eq!(String::from_utf8(output.stdout)?, CLEAN_TEXT);
        } else {
            let report = wire::decode(&output.stdout, emit)?;
            support::assert_success_report(&fixture, &report)?;
        }
        check_assert_eq!(fixture.records()?, before);
    }
    Ok(())
}

#[test]
fn current_issued_replay_returns_eight_for_exact_typed_divergence() -> TestResult {
    let _guard = crate::journal_guard::acquire()?;
    let fixture = Fixture::new()?;
    let journal = FjallJournal::open(&fixture.path, None)?;
    journal.append_strict(&fixture.started(4, 0))?;
    journal.append_strict(&fixture.started(5, 1))?;
    journal.append_strict(&fixture.started(6, 0))?;
    check_condition!(matches!(recover_full_journal(&journal, fixture.run,
        &mut ActionReplayTracker::new(), &[], &[]),
        Err(RecoveryError::ReplayDivergence { step, detail })
        if step == StepIdx::ZERO && detail == "step 0 executed before previous step 1"));
    drop(journal);
    assert_failure(
        &fixture,
        8,
        "error replaying run 8921: replay divergence at step StepIdx(0): step 0 executed before previous step 1",
    )
}

#[test]
fn a_history_that_does_not_start_at_the_first_step_returns_eight() -> TestResult {
    let _guard = crate::journal_guard::acquire()?;
    let fixture = Fixture::new()?;
    let journal = FjallJournal::open(&fixture.path, None)?;
    journal.append_strict(&fixture.started(4, 1))?;
    drop(journal);
    assert_failure(
        &fixture,
        8,
        "error replaying run 8921: replay divergence at step StepIdx(1): the history starts at step 1, not at the workflow's first step",
    )
}

#[test]
fn current_issued_sequence_gap_keeps_storage_exit_five() -> TestResult {
    let _guard = crate::journal_guard::acquire()?;
    let fixture = Fixture::new()?;
    let journal = FjallJournal::open(&fixture.path, None)?;
    journal.insert_event_unchecked(&fixture.started(5, 0))?;
    let error = recover_full_journal(
        &journal,
        fixture.run,
        &mut ActionReplayTracker::new(),
        &[],
        &[],
    )
    .err()
    .ok_or("gap accepted")?;
    check_condition!(
        matches!(&error, RecoveryError::Journal(JournalError::SequenceGap { expected, actual })
        if *expected == EventSeq::new(4) && *actual == EventSeq::new(5))
    );
    let message = format!("error replaying run 8921: {error}");
    drop(journal);
    assert_failure(&fixture, 5, &message)
}

#[test]
fn real_storage_open_failure_keeps_exit_five_and_file_bytes() -> TestResult {
    let _guard = crate::journal_guard::acquire()?;
    let directory = tempfile::tempdir()?;
    let path = directory.path().join("not-a-directory");
    std::fs::write(&path, b"retained storage failure sentinel")?;
    let error = FjallJournal::open(&path, None)
        .err()
        .ok_or("file opened as database")?;
    check_condition!(matches!(&error, JournalError::ProcessLockIo { .. }));
    let fixture = Fixture::at_path(path);
    let message = format!(
        "error opening journal at {}: {error}",
        fixture.path.display()
    );
    for emit in ["text", "yaml", "postcard"] {
        let output = replay(&fixture, emit)?;
        wire::assert_open_error(output, emit, &message)?;
        check_assert_eq!(
            std::fs::read(&fixture.path)?,
            b"retained storage failure sentinel"
        );
    }
    Ok(())
}
