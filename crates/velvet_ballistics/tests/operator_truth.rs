#![forbid(unsafe_code)]
#![cfg(not(miri))]

#[cfg(test)]
#[macro_use]
#[path = "support/test_assertions.rs"]
mod test_assertions;

#[path = "support/journal_guard.rs"]
mod journal_guard;

use vb_core::ids::{ActionId, RunId, StepIdx, WorkflowDigest};
use vb_storage::{EventSeq, FjallJournal, JournalEvent};

type TestResult = Result<(), Box<dyn std::error::Error>>;

fn tempdir() -> std::io::Result<tempfile::TempDir> {
    let root =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/operator-truth-tmp");
    std::fs::create_dir_all(&root)?;
    tempfile::Builder::new()
        .prefix("vb-truth-")
        .tempdir_in(root)
}

fn run_cli(args: &[&std::ffi::OsStr]) -> std::io::Result<std::process::Output> {
    let mut command = std::process::Command::new(env!("CARGO_BIN_EXE_velvet-ballistics"));
    command.args(args);
    let _guard = journal_guard::acquire()?;
    command.output()
}

fn accepted(run: RunId) -> JournalEvent {
    JournalEvent::RunAccepted {
        run,
        seq: EventSeq::ZERO,
        workflow: WorkflowDigest::from_bytes([42; 32]),
    }
}

/// Cancel the run through the real binary and return the status it reports.
fn cancel_status(db: &std::path::Path, run: &str) -> Result<String, Box<dyn std::error::Error>> {
    let output = run_cli(&[
        "cancel".as_ref(),
        run.as_ref(),
        "--db".as_ref(),
        db.as_os_str(),
        "--reason".as_ref(),
        "operator".as_ref(),
        "--emit".as_ref(),
        "yaml".as_ref(),
    ])?;
    let reply =
        serde_saphyr::from_str::<serde_json::Value>(&String::from_utf8_lossy(&output.stdout))?;
    let status = reply
        .get("status")
        .and_then(serde_json::Value::as_str)
        .ok_or("cancel reply has no status")?;
    Ok(status.to_owned())
}

/// A finished run whose action failed at attempt 2 must not be cancelled.
#[test]
fn cancel_leaves_a_finished_run_alone_after_an_action_retry() -> TestResult {
    let dir = tempdir()?;
    let db = dir.path().join("finished.db");
    let run = RunId::new(7);
    let journal = FjallJournal::open(&db, None)?;
    let history = [
        accepted(run),
        JournalEvent::StepStarted {
            run,
            seq: EventSeq::new(1),
            step: StepIdx::ZERO,
            attempt: 1,
        },
        JournalEvent::ActionFailedEvent {
            run,
            seq: EventSeq::new(2),
            step: StepIdx::ZERO,
            action: ActionId::new(9),
            attempt: 2,
        },
        JournalEvent::RunFinished {
            run,
            seq: EventSeq::new(3),
            result: vb_core::ids::SlotIdx::ZERO,
            attempt: 1,
        },
    ];
    for event in &history {
        journal.append_journaled(event)?;
    }
    drop(journal);

    check_assert_eq!(cancel_status(&db, "7")?, "already_terminal");
    let after = FjallJournal::open(&db, None)?.events_for_run_full(run)?;
    check_assert_eq!(after, history.to_vec());
    Ok(())
}

/// A failed run with a retry checkpoint is over; cancel must not turn it into a cancellation.
#[test]
fn cancel_leaves_a_failed_run_with_a_retry_checkpoint_alone() -> TestResult {
    let dir = tempdir()?;
    let db = dir.path().join("failed.db");
    let run = RunId::new(8);
    let journal = FjallJournal::open(&db, None)?;
    let history = [
        accepted(run),
        JournalEvent::StepStarted {
            run,
            seq: EventSeq::new(1),
            step: StepIdx::ZERO,
            attempt: 1,
        },
        JournalEvent::RunFailedEvent {
            run,
            seq: EventSeq::new(2),
            attempt: 1,
        },
        JournalEvent::RetryCheckpoint {
            run,
            seq: EventSeq::new(3),
            attempt: 2,
            step: StepIdx::ZERO,
            payload_digest: [0; 32],
            payload: Vec::new(),
        },
    ];
    for event in &history {
        journal.append_journaled(event)?;
    }
    drop(journal);

    check_assert_eq!(cancel_status(&db, "8")?, "already_terminal");
    let after = FjallJournal::open(&db, None)?.events_for_run_full(run)?;
    check_assert_eq!(after, history.to_vec());
    Ok(())
}

/// A cancelled run cannot be resumed: the CLI refuses and the journal does not change.
#[test]
fn resume_refuses_a_cancelled_run_and_writes_nothing() -> TestResult {
    let dir = tempdir()?;
    let db = dir.path().join("cancelled.db");
    let run = RunId::new(9);
    let journal = FjallJournal::open(&db, None)?;
    let history = [
        accepted(run),
        JournalEvent::RunCancelled {
            run,
            seq: EventSeq::new(1),
            attempt: 1,
            reason: Some("operator".into()),
        },
    ];
    for event in &history {
        journal.append_journaled(event)?;
    }
    drop(journal);

    let output = run_cli(&[
        "resume".as_ref(),
        "9".as_ref(),
        "--db".as_ref(),
        db.as_os_str(),
    ])?;
    check_condition!(
        !output.status.success(),
        "resume of a cancelled run must exit non-zero"
    );
    let stderr = String::from_utf8_lossy(&output.stderr).into_owned();
    let stdout = String::from_utf8_lossy(&output.stdout).into_owned();
    check_condition!(
        format!("{stdout}{stderr}").contains("cancelled and cannot be resumed"),
        "refusal must say why: {stdout} {stderr}"
    );
    let after = FjallJournal::open(&db, None)?.events_for_run_full(run)?;
    check_assert_eq!(after, history.to_vec());
    Ok(())
}

/// A submission with `--durability none` could never run, so it is refused and nothing is stored.
#[test]
fn submit_refuses_durability_none_and_stores_nothing() -> TestResult {
    let dir = tempdir()?;
    let workflow = dir.path().join("wf.yaml");
    std::fs::write(
        &workflow,
        "version: velvet-ballistics/v1\nname: truth\nwhen:\n  manual: {}\nsteps:\n  - id: build_result\n    save:\n      output: saved\n      value: '42'\n  - id: done\n    finish:\n      result: saved\n",
    )?;
    let input = dir.path().join("input.bin");
    std::fs::write(&input, [])?;
    let db = dir.path().join("none.db");

    let output = run_cli(&[
        "submit".as_ref(),
        workflow.as_os_str(),
        "--input-bin".as_ref(),
        input.as_os_str(),
        "--db".as_ref(),
        db.as_os_str(),
        "--durability".as_ref(),
        "none".as_ref(),
    ])?;
    check_assert_eq!(output.status.code(), Some(2));
    let stderr = String::from_utf8_lossy(&output.stderr).into_owned();
    check_condition!(
        stderr.contains("durability none cannot be submitted"),
        "refusal must say why: {stderr}"
    );
    let stored = FjallJournal::open(&db, None)?.events_for_run_full(RunId::new(1))?;
    check_assert_eq!(stored, Vec::new());
    Ok(())
}
