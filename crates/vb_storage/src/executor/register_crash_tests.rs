use super::test_support::scratch_grant;
use super::{ExecutorError, FjallRegister};
use std::os::unix::process::ExitStatusExt;
use std::path::Path;
use std::process::{Command, Output};

type TestResult = Result<(), Box<dyn std::error::Error>>;

const CHILD_TEST: &str = "executor::register_crash_tests::child_commit_then_abort";

fn spawn_child(mode: &str) -> Result<(tempfile::TempDir, Output), Box<dyn std::error::Error>> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("register");
    let current = std::env::current_exe()?;
    let output = Command::new("/bin/sh")
        .arg("-c")
        .arg("ulimit -c 0; exec \"$0\" \"$@\"")
        .arg(current)
        .args(["--exact", CHILD_TEST, "--nocapture", "--test-threads=1"])
        .env("VB_CRASH_REGISTER_PATH", &path)
        .env("VB_CRASH_MODE", mode)
        .output()?;
    Ok((dir, output))
}

#[test]
fn abrupt_crash_after_commit_reopens_all_rows_and_duplicate_retries() -> TestResult {
    let (dir, output) = spawn_child("commit")?;
    let stdout = String::from_utf8_lossy(&output.stdout);
    check_condition!(
        stdout.contains("child-committed"),
        "child must reach the commit marker: {stdout}"
    );
    check_condition!(!output.status.success(), "child must abort");
    check_assert_eq!(
        output.status.signal(),
        Some(6),
        "child must terminate with SIGABRT"
    );
    let mut adapter = FjallRegister::open(&dir.path().join("register"), 2)?;
    let grant = scratch_grant();
    check_assert_eq!(adapter.effect_count()?, 1);
    check_assert_eq!(adapter.value(grant.scope)?, Some(42));
    let receipt = adapter.reconcile(&grant, grant.ticket, 42)?;
    check_assert_eq!(receipt.value(), 42);
    let duplicate = adapter.execute(&grant, grant.ticket, 42)?;
    check_assert_eq!(duplicate, receipt);
    check_assert_eq!(adapter.effect_count()?, 1);
    Ok(())
}

#[test]
fn abrupt_crash_before_commit_leaves_no_partial_rows() -> TestResult {
    let (dir, output) = spawn_child("before")?;
    let stdout = String::from_utf8_lossy(&output.stdout);
    check_condition!(
        stdout.contains("child-ready"),
        "child must open the register before aborting: {stdout}"
    );
    check_condition!(!output.status.success(), "child must abort");
    check_assert_eq!(
        output.status.signal(),
        Some(6),
        "child must terminate with SIGABRT"
    );
    let mut adapter = FjallRegister::open(&dir.path().join("register"), 2)?;
    let grant = scratch_grant();
    check_assert_eq!(adapter.effect_count()?, 0);
    check_assert_eq!(adapter.value(grant.scope)?, None);
    check_condition!(matches!(
        adapter.reconcile(&grant, grant.ticket, 42),
        Err(ExecutorError::ReceiptMissing)
    ));
    Ok(())
}

#[test]
fn child_commit_then_abort() {
    let Ok(path) = std::env::var("VB_CRASH_REGISTER_PATH") else {
        return;
    };
    let Ok(mut adapter) = FjallRegister::open(Path::new(&path), 2) else {
        std::process::exit(3);
    };
    println!("child-ready");
    if matches!(std::env::var("VB_CRASH_MODE").as_deref(), Ok("commit")) {
        let grant = scratch_grant();
        if adapter.commit_effect_for_crash_test(&grant, 42).is_ok() {
            println!("child-committed");
        }
    }
    std::process::abort();
}

#[test]
fn a_receipt_is_given_behind_a_sync() -> TestResult {
    let dir = tempfile::tempdir()?;
    let grant = scratch_grant();
    let mut adapter = FjallRegister::open(&dir.path().join("written"), 2)?;
    adapter.commit_effect_for_crash_test(&grant, 42)?;
    check_condition!(
        adapter.unsynced_bytes()? > 0,
        "the effect alone is not synced"
    );
    adapter.reconcile(&grant, grant.ticket, 42)?;
    check_assert_eq!(adapter.unsynced_bytes()?, 0, "reconcile");
    let mut adapter = FjallRegister::open(&dir.path().join("executed"), 2)?;
    adapter.execute(&grant, grant.ticket, 42)?;
    check_assert_eq!(adapter.effect_count()?, 1);
    check_assert_eq!(adapter.unsynced_bytes()?, 0, "execute");
    Ok(())
}
