#![forbid(unsafe_code)]

#[cfg(test)]
#[macro_use]
#[path = "support/test_assertions.rs"]
mod test_assertions;

#[path = "support/journal_guard.rs"]
mod journal_guard;

use std::ffi::OsString;
use std::path::PathBuf;
use std::process::Command;

use vb_core::RunId;
use vb_storage::EventSeq;
use vb_storage::FjallJournal;
use vb_storage::events::JournalEvent;

struct JournalGuard {
    _temp_dir: tempfile::TempDir,
    db_path: PathBuf,
}

impl JournalGuard {
    fn path(&self) -> &PathBuf {
        &self.db_path
    }
}

type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

fn run_cli(args: Vec<OsString>) -> std::io::Result<std::process::Output> {
    let exe = env!("CARGO_BIN_EXE_velvet-ballistics");
    let _guard = journal_guard::acquire()?;
    Command::new(exe).args(args).output()
}

fn make_args(parts: &[&str]) -> Vec<OsString> {
    parts.iter().map(OsString::from).collect()
}

fn setup_test_journal(events: &[JournalEvent]) -> TestResult<JournalGuard> {
    let root =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/incident-command-tmp");
    std::fs::create_dir_all(&root)?;
    let temp_dir = tempfile::Builder::new()
        .prefix("vb-incident-")
        .tempdir_in(root)?;
    let db_path = temp_dir.path().join("test_db");

    let journal = FjallJournal::open(&db_path, None)?;
    journal.append_strict_batch(events)?;

    Ok(JournalGuard {
        _temp_dir: temp_dir,
        db_path,
    })
}

fn failed_run_events() -> Vec<JournalEvent> {
    vec![
        JournalEvent::StepStarted {
            run: RunId::new(42),
            seq: EventSeq::new(0),
            step: vb_core::ids::StepIdx::new(1),
            attempt: 1,
        },
        JournalEvent::StepStarted {
            run: RunId::new(42),
            seq: EventSeq::new(1),
            step: vb_core::ids::StepIdx::new(2),
            attempt: 1,
        },
        JournalEvent::RunFailedEvent {
            run: RunId::new(42),
            seq: EventSeq::new(2),
            attempt: 1,
        },
    ]
}

fn successful_run_events() -> Vec<JournalEvent> {
    vec![
        JournalEvent::StepStarted {
            run: RunId::new(42),
            seq: EventSeq::new(0),
            step: vb_core::ids::StepIdx::new(1),
            attempt: 1,
        },
        JournalEvent::RunFinished {
            run: RunId::new(42),
            seq: EventSeq::new(1),
            result: vb_core::ids::SlotIdx::new(0),
            attempt: 1,
        },
    ]
}

#[test]
fn t_014_failed_run_yaml_output() -> TestResult {
    let guard = setup_test_journal(&failed_run_events())?;
    let db_path = guard.path();

    let args = make_args(&[
        "incident",
        "42",
        "--db",
        db_path.to_str().ok_or("non-utf8 db path")?,
        "--emit",
        "yaml",
    ]);
    let output = run_cli(args)?;

    let stdout = String::from_utf8_lossy(&output.stdout);
    check_condition!(
        output.status.success(),
        "incident should succeed: status={:?} stderr={:?}",
        output.status,
        String::from_utf8_lossy(&output.stderr)
    );
    check_condition!(
        stdout.contains("run_id"),
        "YAML output should contain run_id field"
    );
    check_condition!(
        stdout.contains("failure_code"),
        "YAML output should contain failure_code field"
    );
    Ok(())
}

#[test]
fn t_015_nonexistent_run_structured_error() -> TestResult {
    let guard = setup_test_journal(&successful_run_events())?;
    let db_path = guard.path();

    let args = make_args(&[
        "incident",
        "99999",
        "--db",
        db_path.to_str().ok_or("non-utf8 db path")?,
        "--emit",
        "yaml",
    ]);
    let output = run_cli(args)?;

    let stderr = String::from_utf8_lossy(&output.stderr);
    check_condition!(
        output.status.code().map(|c| c != 0).unwrap_or(true),
        "non-existent run should return non-zero exit"
    );
    check_condition!(
        stderr.contains("ValidationFailed")
            || stderr.contains("validation")
            || stderr.contains("error"),
        "stderr should contain error indication"
    );
    check_condition!(
        !stderr.to_lowercase().contains("backtrace"),
        "error output must not contain stack traces"
    );
    check_condition!(
        !stderr.contains("at crates/"),
        "error output must not contain source location traces"
    );
    Ok(())
}

#[test]
fn t_016_successful_run_not_incident() -> TestResult {
    let guard = setup_test_journal(&successful_run_events())?;
    let db_path = guard.path();

    let args = make_args(&[
        "incident",
        "42",
        "--db",
        db_path.to_str().ok_or("non-utf8 db path")?,
        "--emit",
        "yaml",
    ]);
    let output = run_cli(args)?;

    check_assert_eq!(
        output.status.code(),
        Some(5),
        "non-failed run should return StorageError"
    );
    Ok(())
}

#[test]
fn t_017_text_output_format() -> TestResult {
    let guard = setup_test_journal(&failed_run_events())?;
    let db_path = guard.path();

    let args = make_args(&[
        "incident",
        "42",
        "--db",
        db_path.to_str().ok_or("non-utf8 db path")?,
        "--emit",
        "text",
    ]);
    let output = run_cli(args)?;

    let stdout = String::from_utf8_lossy(&output.stdout);
    check_condition!(stdout.contains("incident report for run"));
    check_condition!(stdout.contains("RunFailed"));
    Ok(())
}

#[test]
fn t_018_yaml_output_format() -> TestResult {
    let guard = setup_test_journal(&failed_run_events())?;
    let db_path = guard.path();

    let args = make_args(&[
        "incident",
        "42",
        "--db",
        db_path.to_str().ok_or("non-utf8 db path")?,
        "--emit",
        "yaml",
    ]);
    let output = run_cli(args)?;

    let stdout = String::from_utf8_lossy(&output.stdout);
    check_condition!(
        stdout.contains("failure_code"),
        "YAML output should contain failure_code"
    );
    Ok(())
}
