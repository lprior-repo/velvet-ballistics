use super::{assert_cli_success, cli_tempdir, journal_guard, parse_yaml_stdout, run_cli};
use serde_json::{Value, json};
use std::path::Path;
use vb_core::{RunId, StepIdx, WorkflowDigest};
use vb_storage::{EventSeq, FjallJournal, JournalEvent, RunSnapshot};

type TestResult = Result<(), Box<dyn std::error::Error>>;

// MAX is a reserved sequence, so the final storable row is MAX - 1.
const START: u64 = u64::MAX - 3;
const FAILED: u64 = u64::MAX - 2;
const LAST: u64 = u64::MAX - 1;

fn write_tail(journal: &FjallJournal, run: RunId, step: StepIdx) -> TestResult {
    journal.put_snapshot(&RunSnapshot {
        run,
        seq: EventSeq::new(u64::MAX - 4),
        workflow: WorkflowDigest::from_bytes([42; 32]),
        slots: Vec::new(),
        taint: Vec::new(),
    })?;
    journal.append_strict_batch(&[
        JournalEvent::StepStarted {
            run,
            seq: EventSeq::new(START),
            step,
            attempt: 1,
        },
        JournalEvent::StepFailed {
            run,
            seq: EventSeq::new(FAILED),
            step,
            attempt: 1,
        },
        JournalEvent::RunFailedEvent {
            run,
            seq: EventSeq::new(LAST),
            attempt: 1,
        },
    ])?;
    Ok(())
}

fn check_page(
    db: &Path,
    run: u64,
    since: u64,
    until: u64,
    limit: usize,
    expected: &[Value],
) -> TestResult {
    let output = run_cli(&[
        "trace".as_ref(),
        run.to_string().as_ref(),
        "--db".as_ref(),
        db.as_os_str(),
        "--since-seq".as_ref(),
        since.to_string().as_ref(),
        "--until-seq".as_ref(),
        until.to_string().as_ref(),
        "--limit".as_ref(),
        limit.to_string().as_ref(),
        "--emit".as_ref(),
        "yaml".as_ref(),
    ])
    .ok_or("trace failed to start")?;
    assert_cli_success(&output, "trace at sequence boundary");
    let report = parse_yaml_stdout(&output, "trace")?;
    check_assert_eq!(report.get("kind"), Some(&json!("trace_report")));
    check_assert_eq!(report.get("run_id"), Some(&json!(run.to_string())));
    check_assert_eq!(report.get("total"), Some(&json!(expected.len())));
    check_assert_eq!(report.get("trace"), Some(&json!(expected)));
    Ok(())
}

#[test]
fn trace_filters_before_limit_at_u64_max_without_cross_run_bleed() -> TestResult {
    let dir = cli_tempdir()?;
    let db = dir.path();
    {
        let _guard = journal_guard::acquire()?;
        let journal = FjallJournal::open(db, None)?;
        write_tail(&journal, RunId::new(7), StepIdx::new(5))?;
        write_tail(&journal, RunId::new(8), StepIdx::new(9))?;
    }
    let failed = |step: u16| json!({"seq": FAILED, "type":"StepFailed", "step":step, "status":"failed", "attempt":1});
    let terminal = json!({"seq": LAST, "type":"RunFailed", "status":"failed"});
    // A page larger than this run's remaining tail must not include run 8.
    check_page(db, 7, FAILED, u64::MAX, 3, &[failed(5), terminal.clone()])?;
    check_page(db, 7, FAILED, u64::MAX, 1, &[failed(5)])?;
    check_page(db, 7, LAST, u64::MAX, 1, &[terminal])?;
    check_page(db, 7, u64::MAX, u64::MAX, 1, &[])?;
    check_page(db, 7, FAILED, FAILED, 3, &[failed(5)])?;
    check_page(db, 8, FAILED, FAILED, 3, &[failed(9)])
}
