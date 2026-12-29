#![forbid(unsafe_code)]
#[macro_use]
#[path = "support/test_assertions.rs"]
mod test_assertions;
#[path = "support/journal_guard.rs"]
mod journal_guard;

use std::{path::Path, process::Command};
use vb_storage::{EventSeq, FjallJournal, JournalEvent};

type Check = Result<(), Box<dyn std::error::Error>>;

fn missing(db: &Path, left: &str, right: &str, absent: &str) -> Check {
    for format in ["text", "yaml"] {
        let result = Command::new(env!("CARGO_BIN_EXE_velvet-ballistics"))
            .args(["diff", left, right, "--emit", format, "--db"])
            .arg(db)
            .output()?;
        check_condition!(!result.status.success(), "{result:?}");
        check_assert_eq!(result.status.code(), Some(2), "{result:?}");
        let stdout = String::from_utf8(result.stdout)?;
        let stderr = String::from_utf8(result.stderr)?;
        check_condition!(!stdout.contains("no differences found"));
        check_condition!(!stdout.contains("total_differences"));
        if format == "text" {
            check_condition!(
                stderr.contains(&format!("run {absent}: no events found")),
                "{stderr}"
            );
        } else {
            let report: serde_json::Value = serde_saphyr::from_str(&stderr)?;
            check_assert_eq!(
                report.get("success").and_then(serde_json::Value::as_bool),
                Some(false)
            );
            check_assert_eq!(
                report.get("status").and_then(serde_json::Value::as_str),
                Some("not_found")
            );
            check_assert_eq!(
                report.get("run_id").and_then(serde_json::Value::as_str),
                Some(absent)
            );
        }
    }
    Ok(())
}

#[test]
fn journal_diff_refuses_either_or_both_absent_runs() -> Check {
    let _guard = journal_guard::acquire()?;
    let dir = tempfile::tempdir()?;
    let db = dir.path();
    let journal = FjallJournal::open(db, None)?;
    journal.append_strict(&JournalEvent::RunAccepted {
        run: vb_core::RunId::new(101),
        seq: EventSeq::ZERO,
        workflow: vb_core::WorkflowDigest::from_bytes([1; 32]),
    })?;
    drop(journal);
    let present = Command::new(env!("CARGO_BIN_EXE_velvet-ballistics"))
        .args(["diff", "101", "101", "--db"])
        .arg(db)
        .output()?;
    check_condition!(present.status.success(), "{present:?}");
    check_condition!(String::from_utf8(present.stdout)?.contains("no differences found"));
    missing(db, "101", "902", "902")?;
    missing(db, "902", "101", "902")?;
    missing(db, "902", "903", "902")
}
