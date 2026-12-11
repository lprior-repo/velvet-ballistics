#![forbid(unsafe_code)]
//! Integration tests for the `incident` command — vb-qi37.17.1.
//!
//! These tests create a temporary journal, populate it with events, and
//! invoke the velvet-ballistics CLI binary to verify end-to-end behavior.

use std::ffi::OsString;
use std::path::PathBuf;
use std::process::Command;

use vb_core::RunId;
use vb_storage::EventSeq;
use vb_storage::FjallJournal;
use vb_storage::events::JournalEvent;

/// A guard that holds a temp directory and the path to a journal inside it.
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

/// Helper: run the velvet-ballistics binary with the given arguments.
fn run_cli(args: Vec<OsString>) -> std::io::Result<std::process::Output> {
    let exe = env!("CARGO_BIN_EXE_velvet-ballistics");
    Command::new(exe).args(args).output()
}

/// Helper to build OsString args from str parts.
fn make_args(parts: &[&str]) -> Vec<OsString> {
    parts.iter().map(|s| OsString::from(s)).collect()
}

/// Create a temporary FjallJournal and append events to it.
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

/// Build a minimal set of events for a failed run.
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

/// Build events for a successful run.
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

// ---------------------------------------------------------------------------
// T-014: Failed run → JSON output
// ---------------------------------------------------------------------------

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
    assert!(
        output.status.success(),
        "incident should succeed: status={:?} stderr={:?}",
        output.status,
        String::from_utf8_lossy(&output.stderr)
    );
    // Verify YAML output contains expected fields
    assert!(
        stdout.contains("run_id"),
        "YAML output should contain run_id field"
    );
    assert!(
        stdout.contains("failure_code"),
        "YAML output should contain failure_code field"
    );
    Ok(())
}

// ---------------------------------------------------------------------------
// T-015: Non-existent run → structured error on stderr
// ---------------------------------------------------------------------------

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

    // Error output is written to stderr as text.
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        output.status.code().map(|c| c != 0).unwrap_or(true),
        "non-existent run should return non-zero exit"
    );
    // Check that stderr contains error indication (YAML or text format)
    assert!(
        stderr.contains("ValidationFailed")
            || stderr.contains("validation")
            || stderr.contains("error"),
        "stderr should contain error indication"
    );
    // POST-003 / INV-002: no stack traces in error output
    assert!(
        !stderr.to_lowercase().contains("backtrace"),
        "error output must not contain stack traces"
    );
    assert!(
        !stderr.contains("at crates/"),
        "error output must not contain source location traces"
    );
    Ok(())
}

// ---------------------------------------------------------------------------
// T-016: Successful run → no failure fields populated
// ---------------------------------------------------------------------------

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

    // The YAML report should not contain failure indicators for a successful run.
    // POST-004: non-failed run should return StorageError (exit code 5)
    assert_eq!(
        output.status.code(),
        Some(5),
        "non-failed run should return StorageError"
    );
    Ok(())
}

// ---------------------------------------------------------------------------
// T-017: Text output format
// ---------------------------------------------------------------------------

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
    assert!(stdout.contains("incident report for run"));
    assert!(stdout.contains("RunFailed"));
    Ok(())
}

// ---------------------------------------------------------------------------
// T-018: YAML output format
// ---------------------------------------------------------------------------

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
    assert!(
        stdout.contains("failure_code"),
        "YAML output should contain failure_code"
    );
    Ok(())
}
