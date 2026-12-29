#![forbid(unsafe_code)]
#![cfg(not(miri))]
#[macro_use]
#[path = "support/test_assertions.rs"]
mod test_assertions;
#[path = "support/journal_guard.rs"]
mod journal_guard;
use serde_json::Value;
use std::process::Command;
use vb_core::ids::{RunId, StepIdx, WorkflowDigest};
use vb_storage::{EventSeq, FjallJournal, JournalEvent};
type Check<T = ()> = Result<T, Box<dyn std::error::Error>>;

fn cli() -> Command {
    Command::new(env!("CARGO_BIN_EXE_velvet-ballistics"))
}
fn yaml(command: &mut Command, code: i32) -> Check<Value> {
    let out = command.args(["--emit", "yaml"]).output()?;
    check_assert_eq!(out.status.code(), Some(code), "{out:?}");
    Ok(serde_saphyr::from_str(std::str::from_utf8(&out.stdout)?)?)
}

#[test]
fn standalone_status_disclaims_connection() -> Check {
    let _guard = journal_guard::acquire()?;
    let status = yaml(cli().arg("status"), 0)?;
    check_assert_eq!(status.get("connected"), Some(&Value::Bool(false)));
    let text = cli().arg("status").output()?;
    check_condition!(text.status.success());
    check_condition!(
        std::str::from_utf8(&text.stdout)?
            .lines()
            .any(|line| line == "connected: false")
    );
    Ok(())
}

#[test]
fn bench_run_waiting_for_an_answer_is_not_success() -> Check {
    let _guard = journal_guard::acquire()?;
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("question.yaml");
    std::fs::write(
        &path,
        include_str!("../../vb_runtime/tests/fixtures/checkpoint/question.yaml"),
    )?;
    let result = yaml(cli().arg("bench-run").arg(path), 1)?;
    check_assert_eq!(result.get("success"), Some(&Value::Bool(false)));
    for (key, n) in [("submitted", 1), ("completed", 0), ("failed", 0)] {
        check_assert_eq!(
            result
                .pointer(&format!("/runtime/{key}"))
                .and_then(Value::as_u64),
            Some(n)
        );
    }
    Ok(())
}

#[test]
fn ai_context_sees_failure_past_checkpoint_and_names_observed_step() -> Check {
    let _guard = journal_guard::acquire()?;
    let dir = tempfile::tempdir()?;
    let db = dir.path();
    let run = RunId::new(831);
    let step = StepIdx::new(7);
    let history = [
        JournalEvent::RunAccepted {
            run,
            seq: EventSeq::ZERO,
            workflow: WorkflowDigest::from_bytes([42; 32]),
        },
        JournalEvent::StepStarted {
            run,
            seq: EventSeq::new(1),
            step,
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
            step,
            attempt: 2,
            payload_digest: [0; 32],
            payload: Vec::new(),
        },
    ];
    let journal = FjallJournal::open(db, None)?;
    for event in &history {
        journal.append_journaled(event)?;
    }
    drop(journal);
    let context = yaml(cli().args(["ai-context", "831", "--db"]).arg(db), 0)?;
    let commands = context
        .get("suggested_next_cli_commands")
        .and_then(Value::as_array)
        .ok_or("missing commands")?;
    let prefix = format!("831 --db {}", db.display());
    for (verb, extra) in [("incident", ""), ("retry", " --step 7")] {
        check_condition!(
            commands.contains(&Value::String(format!(
                "velvet-ballistics {verb} {prefix}{extra} --emit yaml"
            ))),
            "{commands:?}"
        );
    }
    check_condition!(
        !commands
            .iter()
            .filter_map(Value::as_str)
            .any(|s| s.starts_with("velvet-ballistics resume "))
    );
    // Preserve the path as one argument even under a spaced test root. A
    // deliberately corrupt checkpoint must reach validation, not usage help.
    let retry = commands
        .iter()
        .filter_map(Value::as_str)
        .find_map(|s| s.strip_prefix("velvet-ballistics retry "))
        .ok_or("no retry command")?;
    let (before, after) = retry
        .split_once(db.to_str().ok_or("non-UTF8 test path")?)
        .ok_or("retry omitted DB path")?;
    let out = cli()
        .arg("retry")
        .args(before.split_whitespace())
        .arg(db)
        .args(after.split_whitespace())
        .output()?;
    check_assert_eq!(out.status.code(), Some(9));
    check_condition!(out.stdout.is_empty());
    let refusal: Value = serde_saphyr::from_str(std::str::from_utf8(&out.stderr)?)?;
    check_assert_eq!(
        refusal,
        serde_json::json!({
            "error": "retry checkpoint payload digest mismatch",
            "observed_failed_step": 7, "requested_step": 7, "success": false
        })
    );
    check_assert_eq!(
        FjallJournal::open(db, None)?.events_for_run_full(run)?,
        history.to_vec()
    );
    Ok(())
}
