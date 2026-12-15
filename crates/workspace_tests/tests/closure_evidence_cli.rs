use velvet_ballistics_workspace_tests::{ensure, try_assert_eq, try_assert_ne};

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::process;

const TEST_ROOT: &str = ".evidence/vb-jpq7.48/scratch/closure-evidence-tests";

#[path = "closure_evidence_cli/provenance.rs"]
mod provenance;

fn setup_test(name: &str) -> std::result::Result<TestFixture, Box<dyn std::error::Error>> {
    let pid = std::process::id();
    let rel_dir = format!("{}/{}/{}", TEST_ROOT, pid, name);
    fs::create_dir_all(&rel_dir)?;
    let abs_dir = fs::canonicalize(&rel_dir)?;

    let bin_dir = abs_dir.join("bin");
    fs::create_dir_all(&bin_dir).map_err(|error| format!("failed to create bin dir: {error:?}"))?;
    let abs_bin_dir = fs::canonicalize(&bin_dir)
        .map_err(|error| format!("failed to canonicalize bin dir: {error:?}"))?;

    let bd_path = abs_bin_dir.join("bd");
    let script = "#!/bin/sh\n\
        echo \"$PWD\" > \"${BD_CWD_CAPTURE}\"\n\
        for arg in \"$@\"; do\n\
          printf '%s\\n' \"$arg\" >> \"${BD_ARGS_CAPTURE}\"\n\
        done\n\
        case \"$1\" in\n\
          list)\n\
            if [ \"${BD_RESPONSE}\" != \"\" ]; then\n\
              /usr/bin/cat \"${BD_RESPONSE}\"\n\
            else\n\
              echo '[]'\n\
            fi\n\
            ;;\n\
          *)\n\
            exit 1\n\
            ;;\n\
        esac\n"
        .to_string();
    fs::write(&bd_path, script).map_err(|error| format!("failed to write bd script: {error:?}"))?;
    fs::set_permissions(&bd_path, PermissionsExt::from_mode(0o755))
        .map_err(|error| format!("failed to make bd executable: {error:?}"))?;

    let beads_dir = abs_dir.join(".beads/vb-jpq7");
    fs::create_dir_all(&beads_dir)
        .map_err(|error| format!("failed to create beads dir: {error:?}"))?;

    Ok(TestFixture {
        dir: abs_dir.to_string_lossy().to_string(),
        bin_dir: abs_bin_dir.to_string_lossy().to_string(),
    })
}

struct TestFixture {
    dir: String,
    bin_dir: String,
}

fn cleanup_test(fixture: TestFixture) -> std::result::Result<(), Box<dyn std::error::Error>> {
    fs::remove_dir_all(&fixture.dir)
        .map_err(|error| format!("failed to remove test dir: {error:?}"))?;

    Ok(())
}

fn write_file(path: &str, content: &str) -> std::result::Result<(), Box<dyn std::error::Error>> {
    fs::write(path, content).map_err(|error| format!("failed to write fixture file: {error:?}"))?;

    Ok(())
}

fn write_manifest(
    dir: &str,
    rows: &[serde_json::Value],
) -> std::result::Result<String, Box<dyn std::error::Error>> {
    let path = format!("{}/.beads/vb-jpq7/closure-evidence-manifest.jsonl", dir);
    let mut text = String::new();
    for row in rows {
        text.push_str(
            &serde_json::to_string(row).map_err(|error| format!("fixture operation: {error:?}"))?,
        );
        text.push('\n');
    }
    write_file(&path, &text)?;
    Ok(path)
}

fn write_bd_response(
    dir: &str,
    json: &str,
) -> std::result::Result<String, Box<dyn std::error::Error>> {
    let path = format!("{}/bd-response.json", dir);
    write_file(&path, json)?;
    Ok(path)
}

fn run_checker(
    fixture: &TestFixture,
    bd_response: &str,
    manifest: &str,
) -> std::result::Result<(i32, String, String), Box<dyn std::error::Error>> {
    let cwd_capture = format!("{}/bd-cwd.txt", fixture.dir);
    let args_capture = format!("{}/bd-args.txt", fixture.dir);
    write_file(&args_capture, "")?;

    let output = process::Command::new(env!("CARGO_BIN_EXE_closure-evidence"))
        .arg("--parent")
        .arg("vb-jpq7")
        .arg("--manifest")
        .arg(manifest)
        .arg("--bd-workdir")
        .arg(&fixture.dir)
        .env("PATH", &fixture.bin_dir)
        .env("BD_RESPONSE", bd_response)
        .env("BD_CWD_CAPTURE", &cwd_capture)
        .env("BD_ARGS_CAPTURE", &args_capture)
        .output()
        .map_err(|error| format!("failed to run checker: {error:?}"))?;

    check_bd_args(&cwd_capture, &args_capture, &fixture.dir)?;

    let exit_code = output.status.code().unwrap_or(-1);
    let stdout = String::from_utf8_lossy(&output.stdout).to_string();
    let stderr = String::from_utf8_lossy(&output.stderr).to_string();
    Ok((exit_code, stdout, stderr))
}

fn check_bd_args(
    cwd_capture: &str,
    args_capture: &str,
    expected_cwd: &str,
) -> std::result::Result<(), Box<dyn std::error::Error>> {
    let actual_cwd = fs::read_to_string(cwd_capture)
        .map_err(|error| format!("failed to read bd cwd capture: {error:?}"))?
        .trim()
        .to_string();
    try_assert_eq!(
        actual_cwd,
        expected_cwd,
        "bd was not called with expected cwd"
    )?;

    let args_text = fs::read_to_string(args_capture)
        .map_err(|error| format!("failed to read bd args capture: {error:?}"))?;
    let actual_args: Vec<&str> = args_text.lines().filter(|line| !line.is_empty()).collect();

    let expected_args = [
        "list", "--parent", "vb-jpq7", "--status", "all", "--json", "-n", "0",
    ];

    try_assert_eq!(
        actual_args,
        expected_args,
        "bd was not called with expected args"
    )?;

    Ok(())
}

#[test]
fn valid_closure_evidence_passes() -> std::result::Result<(), Box<dyn std::error::Error>> {
    let fixture = setup_test("valid")?;
    let children = vec![
        serde_json::json!({"id": "vb-jpq7.1", "status": "closed", "close_reason": "done"}),
        serde_json::json!({"id": "vb-jpq7.2", "status": "open"}),
    ];
    let response_path = write_bd_response(
        &fixture.dir,
        &serde_json::to_string(&children)
            .map_err(|error| format!("fixture operation: {error:?}"))?,
    )?;

    let raw_log_path = format!("{}/raw.log", fixture.dir);
    write_file(
        &raw_log_path,
        &format!(
            "command: cargo test\ncwd: {}\ntimestamp: 2026-01-01T00:00:00Z\nexit_code: 0\nstdout: pass\n",
            fixture.dir
        ),
    )?;

    let row = serde_json::json!({
        "bead_id": "vb-jpq7.1",
        "command": "cargo test",
        "cwd": fixture.dir,
        "commit_sha": "abcdef1",
        "tool_version": "cargo 1.91.0-nightly",
        "timestamp": "2026-01-01T00:00:00Z",
        "raw_log_path": raw_log_path,
        "stdout_summary": "1 passed",
        "stderr_summary": "empty",
        "exit_code": 0,
        "status": "PASS",
        "evidence_kind": "raw-command"
    });

    let manifest = write_manifest(&fixture.dir, &[row])?;
    let (code, stdout, stderr) = run_checker(&fixture, &response_path, &manifest)?;

    try_assert_eq!(code, 0, "expected exit 0, got {}. stderr: {}", code, stderr)?;
    ensure!(stdout.contains("VB_JPQ7_CLOSURE_EVIDENCE_PASS"))?;
    cleanup_test(fixture)?;

    Ok(())
}

#[test]
fn missing_closure_evidence_fails() -> std::result::Result<(), Box<dyn std::error::Error>> {
    let fixture = setup_test("missing")?;
    let children =
        vec![serde_json::json!({"id": "vb-jpq7.1", "status": "closed", "close_reason": "done"})];
    let response_path = write_bd_response(
        &fixture.dir,
        &serde_json::to_string(&children)
            .map_err(|error| format!("fixture operation: {error:?}"))?,
    )?;

    write_manifest(&fixture.dir, &[])?;
    let manifest = format!(
        "{}/.beads/vb-jpq7/closure-evidence-manifest.jsonl",
        fixture.dir
    );
    let (code, _, _) = run_checker(&fixture, &response_path, &manifest)?;

    try_assert_eq!(code, 1, "expected exit 1, got {}", code)?;
    cleanup_test(fixture)?;

    Ok(())
}

#[test]
fn self_test_mode_passes() -> std::result::Result<(), Box<dyn std::error::Error>> {
    let output = process::Command::new(env!("CARGO_BIN_EXE_closure-evidence"))
        .arg("--self-test")
        .output()
        .map_err(|error| format!("failed to run self-test: {error:?}"))?;

    let exit_code = output.status.code().unwrap_or(-1);
    let stdout = String::from_utf8_lossy(&output.stdout);

    try_assert_eq!(exit_code, 0, "self-test exit code: {}", exit_code)?;
    ensure!(stdout.contains("SELF_TEST_PASS"), "stdout: {}", stdout)?;

    Ok(())
}

#[test]
fn bad_marker_in_evidence_is_rejected() -> std::result::Result<(), Box<dyn std::error::Error>> {
    let fixture = setup_test("bad-marker")?;
    let children =
        vec![serde_json::json!({"id": "vb-jpq7.1", "status": "closed", "close_reason": "done"})];
    let response_path = write_bd_response(
        &fixture.dir,
        &serde_json::to_string(&children)
            .map_err(|error| format!("fixture operation: {error:?}"))?,
    )?;

    let raw_log_path = format!("{}/raw.log", fixture.dir);
    write_file(
        &raw_log_path,
        &format!(
            "command: cargo test\ncwd: {}\ntimestamp: 2026-01-01T00:00:00Z\nexit_code: 0\nstdout: pass\n",
            fixture.dir
        ),
    )?;

    let row = serde_json::json!({
        "bead_id": "vb-jpq7.1",
        "command": "cargo test",
        "cwd": fixture.dir,
        "commit_sha": "abcdef1",
        "tool_version": "cargo 1.91.0-nightly",
        "timestamp": "2026-01-01T00:00:00Z",
        "raw_log_path": raw_log_path,
        "stdout_summary": "subagent-only result",
        "stderr_summary": "empty",
        "exit_code": 0,
        "status": "PASS",
        "evidence_kind": "raw-command"
    });

    let manifest = write_manifest(&fixture.dir, &[row])?;
    let (code, stdout, stderr) = run_checker(&fixture, &response_path, &manifest)?;

    try_assert_eq!(code, 1, "expected exit 1, got {}", code)?;
    let combined = format!("{}{}", stdout, stderr);
    ensure!(
        combined.contains("rejected"),
        "should report rejected marker"
    )?;
    cleanup_test(fixture)?;

    Ok(())
}

#[test]
fn missing_required_field_is_rejected() -> std::result::Result<(), Box<dyn std::error::Error>> {
    let fixture = setup_test("missing-field")?;
    let children =
        vec![serde_json::json!({"id": "vb-jpq7.1", "status": "closed", "close_reason": "done"})];
    let response_path = write_bd_response(
        &fixture.dir,
        &serde_json::to_string(&children)
            .map_err(|error| format!("fixture operation: {error:?}"))?,
    )?;

    let raw_log_path = format!("{}/raw.log", fixture.dir);
    write_file(
        &raw_log_path,
        &format!(
            "command: cargo test\ncwd: {}\ntimestamp: 2026-01-01T00:00:00Z\nexit_code: 0\nstdout: pass\n",
            fixture.dir
        ),
    )?;

    let row = serde_json::json!({
        "bead_id": "vb-jpq7.1",
        "cwd": fixture.dir,
        "commit_sha": "abcdef1",
        "tool_version": "cargo 1.91.0-nightly",
        "timestamp": "2026-01-01T00:00:00Z",
        "raw_log_path": raw_log_path,
        "stdout_summary": "1 passed",
        "stderr_summary": "empty",
        "exit_code": 0,
        "status": "PASS",
        "evidence_kind": "raw-command"
    });

    let manifest = write_manifest(&fixture.dir, &[row])?;
    let (code, stdout, stderr) = run_checker(&fixture, &response_path, &manifest)?;

    try_assert_eq!(code, 1, "expected exit 1, got {}", code)?;
    let combined = format!("{}{}", stdout, stderr);
    ensure!(
        combined.contains("missing required field"),
        "should report missing field"
    )?;
    cleanup_test(fixture)?;

    Ok(())
}

#[test]
fn invalid_commit_sha_is_rejected() -> std::result::Result<(), Box<dyn std::error::Error>> {
    let fixture = setup_test("bad-sha")?;
    let children =
        vec![serde_json::json!({"id": "vb-jpq7.1", "status": "closed", "close_reason": "done"})];
    let response_path = write_bd_response(
        &fixture.dir,
        &serde_json::to_string(&children)
            .map_err(|error| format!("fixture operation: {error:?}"))?,
    )?;

    let raw_log_path = format!("{}/raw.log", fixture.dir);
    write_file(
        &raw_log_path,
        &format!(
            "command: cargo test\ncwd: {}\ntimestamp: 2026-01-01T00:00:00Z\nexit_code: 0\nstdout: pass\n",
            fixture.dir
        ),
    )?;

    let row = serde_json::json!({
        "bead_id": "vb-jpq7.1",
        "command": "cargo test",
        "cwd": fixture.dir,
        "commit_sha": "not-a-sha",
        "tool_version": "cargo 1.91.0-nightly",
        "timestamp": "2026-01-01T00:00:00Z",
        "raw_log_path": raw_log_path,
        "stdout_summary": "1 passed",
        "stderr_summary": "empty",
        "exit_code": 0,
        "status": "PASS",
        "evidence_kind": "raw-command"
    });

    let manifest = write_manifest(&fixture.dir, &[row])?;
    let (code, stdout, stderr) = run_checker(&fixture, &response_path, &manifest)?;

    try_assert_eq!(code, 1, "expected exit 1, got {}", code)?;
    let combined = format!("{}{}", stdout, stderr);
    ensure!(
        combined.contains("invalid commit_sha"),
        "should report invalid sha"
    )?;
    cleanup_test(fixture)?;

    Ok(())
}

#[test]
fn non_integer_exit_code_is_rejected() -> std::result::Result<(), Box<dyn std::error::Error>> {
    let fixture = setup_test("non-integer-exit")?;
    let children =
        vec![serde_json::json!({"id": "vb-jpq7.1", "status": "closed", "close_reason": "done"})];
    let response_path = write_bd_response(
        &fixture.dir,
        &serde_json::to_string(&children)
            .map_err(|error| format!("fixture operation: {error:?}"))?,
    )?;

    let raw_log_path = format!("{}/raw.log", fixture.dir);
    write_file(
        &raw_log_path,
        &format!(
            "command: cargo test\ncwd: {}\ntimestamp: 2026-01-01T00:00:00Z\nexit_code: 0\nstdout: pass\n",
            fixture.dir
        ),
    )?;

    let row = serde_json::json!({
        "bead_id": "vb-jpq7.1",
        "command": "cargo test",
        "cwd": fixture.dir,
        "commit_sha": "abcdef1",
        "tool_version": "cargo 1.91.0-nightly",
        "timestamp": "2026-01-01T00:00:00Z",
        "raw_log_path": raw_log_path,
        "stdout_summary": "1 passed",
        "stderr_summary": "empty",
        "exit_code": "0",
        "status": "PASS",
        "evidence_kind": "raw-command"
    });

    let manifest = write_manifest(&fixture.dir, &[row])?;
    let (code, stdout, stderr) = run_checker(&fixture, &response_path, &manifest)?;

    try_assert_eq!(code, 1, "expected exit 1, got {}", code)?;
    let combined = format!("{}{}", stdout, stderr);
    ensure!(
        combined.contains("exit_code must be integer"),
        "should report non-integer exit"
    )?;
    cleanup_test(fixture)?;

    Ok(())
}

#[test]
fn invalid_timestamp_is_rejected() -> std::result::Result<(), Box<dyn std::error::Error>> {
    let fixture = setup_test("bad-timestamp")?;
    let children =
        vec![serde_json::json!({"id": "vb-jpq7.1", "status": "closed", "close_reason": "done"})];
    let response_path = write_bd_response(
        &fixture.dir,
        &serde_json::to_string(&children)
            .map_err(|error| format!("fixture operation: {error:?}"))?,
    )?;

    let raw_log_path = format!("{}/raw.log", fixture.dir);
    write_file(
        &raw_log_path,
        &format!(
            "command: cargo test\ncwd: {}\ntimestamp: 2026-01-01T00:00:00Z\nexit_code: 0\nstdout: pass\n",
            fixture.dir
        ),
    )?;

    let row = serde_json::json!({
        "bead_id": "vb-jpq7.1",
        "command": "cargo test",
        "cwd": fixture.dir,
        "commit_sha": "abcdef1",
        "tool_version": "cargo 1.91.0-nightly",
        "timestamp": "yesterday",
        "raw_log_path": raw_log_path,
        "stdout_summary": "1 passed",
        "stderr_summary": "empty",
        "exit_code": 0,
        "status": "PASS",
        "evidence_kind": "raw-command"
    });

    let manifest = write_manifest(&fixture.dir, &[row])?;
    let (code, stdout, stderr) = run_checker(&fixture, &response_path, &manifest)?;

    try_assert_eq!(code, 1, "expected exit 1, got {}", code)?;
    let combined = format!("{}{}", stdout, stderr);
    ensure!(
        combined.contains("timestamp is not"),
        "should report invalid timestamp"
    )?;
    cleanup_test(fixture)?;

    Ok(())
}

#[test]
fn split_followup_nonzero_row_passes_with_resolution()
-> std::result::Result<(), Box<dyn std::error::Error>> {
    let fixture = setup_test("split-followup")?;
    let children =
        vec![serde_json::json!({"id": "vb-jpq7.1", "status": "closed", "close_reason": "done"})];
    let response_path = write_bd_response(
        &fixture.dir,
        &serde_json::to_string(&children)
            .map_err(|error| format!("fixture operation: {error:?}"))?,
    )?;

    let raw_log_path = format!("{}/split.log", fixture.dir);
    write_file(
        &raw_log_path,
        &format!(
            "command: cargo test\ncwd: {}\ntimestamp: 2026-01-01T00:00:00Z\nexit_code: 1\nstdout: fail\n",
            fixture.dir
        ),
    )?;

    let row = serde_json::json!({
        "bead_id": "vb-jpq7.1",
        "command": "cargo test",
        "cwd": fixture.dir,
        "commit_sha": "abcdef1",
        "tool_version": "cargo 1.91.0-nightly",
        "timestamp": "2026-01-01T00:00:00Z",
        "raw_log_path": raw_log_path,
        "stdout_summary": "failures",
        "stderr_summary": "empty",
        "exit_code": 1,
        "status": "FAIL",
        "evidence_kind": "raw-command",
        "resolution_kind": "split_followup",
        "resolution_rationale": "will be fixed in followup bead",
        "split_bead_id": "vb-rud5"
    });

    let manifest = write_manifest(&fixture.dir, &[row])?;
    let (code, stdout, stderr) = run_checker(&fixture, &response_path, &manifest)?;

    try_assert_eq!(
        code,
        0,
        "split-followup should pass. exit: {} stderr: {}",
        code,
        stderr
    )?;
    ensure!(stdout.contains("VB_JPQ7_CLOSURE_EVIDENCE_PASS"))?;
    cleanup_test(fixture)?;

    Ok(())
}

#[test]
fn nonzero_row_without_resolution_fails() -> std::result::Result<(), Box<dyn std::error::Error>> {
    let fixture = setup_test("no-resolution")?;
    let children =
        vec![serde_json::json!({"id": "vb-jpq7.1", "status": "closed", "close_reason": "done"})];
    let response_path = write_bd_response(
        &fixture.dir,
        &serde_json::to_string(&children)
            .map_err(|error| format!("fixture operation: {error:?}"))?,
    )?;

    let raw_log_path = format!("{}/raw.log", fixture.dir);
    write_file(
        &raw_log_path,
        &format!(
            "command: cargo test\ncwd: {}\ntimestamp: 2026-01-01T00:00:00Z\nexit_code: 1\nstdout: fail\n",
            fixture.dir
        ),
    )?;

    let row = serde_json::json!({
        "bead_id": "vb-jpq7.1",
        "command": "cargo test",
        "cwd": fixture.dir,
        "commit_sha": "abcdef1",
        "tool_version": "cargo 1.91.0-nightly",
        "timestamp": "2026-01-01T00:00:00Z",
        "raw_log_path": raw_log_path,
        "stdout_summary": "failures",
        "stderr_summary": "empty",
        "exit_code": 1,
        "status": "FAIL",
        "evidence_kind": "raw-command"
    });

    let manifest = write_manifest(&fixture.dir, &[row])?;
    let (code, stdout, stderr) = run_checker(&fixture, &response_path, &manifest)?;

    try_assert_eq!(
        code,
        1,
        "nonzero without resolution should fail. exit: {}",
        code
    )?;
    let combined = format!("{}{}", stdout, stderr);
    ensure!(
        combined.contains("resolution_kind"),
        "should report missing resolution"
    )?;
    cleanup_test(fixture)?;

    Ok(())
}

#[test]
fn empty_bd_list_returns_exit2() -> std::result::Result<(), Box<dyn std::error::Error>> {
    let fixture = setup_test("empty-list")?;
    write_bd_response(&fixture.dir, "[]")?;

    write_manifest(&fixture.dir, &[])?;
    let manifest = format!(
        "{}/.beads/vb-jpq7/closure-evidence-manifest.jsonl",
        fixture.dir
    );
    let (code, stdout, _) = run_checker(
        &fixture,
        &format!("{}/bd-response.json", fixture.dir),
        &manifest,
    )?;

    try_assert_eq!(code, 2, "expected exit 2 for empty list, got {}", code)?;
    ensure!(
        !stdout.contains("VB_JPQ7_CLOSURE_EVIDENCE_PASS"),
        "should not report pass"
    )?;
    cleanup_test(fixture)?;

    Ok(())
}

#[test]
fn child_after_position50_is_validated() -> std::result::Result<(), Box<dyn std::error::Error>> {
    let fixture = setup_test("position50")?;

    let mut children = Vec::new();
    for i in 1..=55 {
        children.push(serde_json::json!({
            "id": format!("vb-jpq7.{}", i),
            "status": "closed",
            "close_reason": "done"
        }));
    }
    let response_path = write_bd_response(
        &fixture.dir,
        &serde_json::to_string(&children)
            .map_err(|error| format!("fixture operation: {error:?}"))?,
    )?;

    let mut rows = Vec::new();
    for i in 1..=54 {
        rows.push(serde_json::json!({
            "bead_id": format!("vb-jpq7.{}", i),
            "command": "cargo test",
            "cwd": fixture.dir,
            "commit_sha": "abcdef1",
            "tool_version": "cargo 1.91.0-nightly",
            "timestamp": "2026-01-01T00:00:00Z",
            "raw_log_path": format!("{}/raw{}.log", fixture.dir, i),
            "stdout_summary": "1 passed",
            "stderr_summary": "empty",
            "exit_code": 0,
            "status": "PASS",
            "evidence_kind": "raw-command"
        }));
    }
    write_manifest(&fixture.dir, &rows)?;
    let manifest = format!(
        "{}/.beads/vb-jpq7/closure-evidence-manifest.jsonl",
        fixture.dir
    );

    let (code, stdout, stderr) = run_checker(&fixture, &response_path, &manifest)?;

    try_assert_eq!(
        code,
        1,
        "expected exit 1 for missing evidence at position 55, got {}",
        code
    )?;
    let combined = format!("{}{}", stdout, stderr);
    ensure!(
        combined.contains("vb-jpq7.55"),
        "should report missing evidence for child 55"
    )?;
    cleanup_test(fixture)?;

    Ok(())
}

#[test]
fn missing_manifest_is_validation_failure() -> std::result::Result<(), Box<dyn std::error::Error>> {
    let fixture = setup_test("missing-manifest")?;
    let children =
        vec![serde_json::json!({"id": "vb-jpq7.1", "status": "closed", "close_reason": "done"})];
    let response_path = write_bd_response(
        &fixture.dir,
        &serde_json::to_string(&children)
            .map_err(|error| format!("fixture operation: {error:?}"))?,
    )?;

    let manifest = format!(
        "{}/.beads/vb-jpq7/closure-evidence-manifest.jsonl",
        fixture.dir
    );
    let (code, stdout, _) = run_checker(&fixture, &response_path, &manifest)?;

    try_assert_eq!(
        code,
        1,
        "expected exit 1 for missing manifest, got {}",
        code
    )?;
    ensure!(
        stdout.contains("VB_JPQ7_CLOSURE_EVIDENCE_FAIL"),
        "should have FAIL marker"
    )?;
    ensure!(
        stdout.contains("cannot read manifest"),
        "should report manifest read error"
    )?;
    cleanup_test(fixture)?;

    Ok(())
}

#[test]
fn row_exit_code_must_match_log_exit_code() -> std::result::Result<(), Box<dyn std::error::Error>> {
    let fixture = setup_test("exit-code-mismatch")?;
    let children =
        vec![serde_json::json!({"id": "vb-jpq7.1", "status": "closed", "close_reason": "done"})];
    let response_path = write_bd_response(
        &fixture.dir,
        &serde_json::to_string(&children)
            .map_err(|error| format!("fixture operation: {error:?}"))?,
    )?;

    let raw_log_path = format!("{}/raw.log", fixture.dir);
    write_file(
        &raw_log_path,
        &format!(
            "command: cargo test\ncwd: {}\ntimestamp: 2026-01-01T00:00:00Z\nexit_code: 1\nstdout: fail\n",
            fixture.dir
        ),
    )?;

    let row = serde_json::json!({
        "bead_id": "vb-jpq7.1",
        "command": "cargo test",
        "cwd": fixture.dir,
        "commit_sha": "abcdef1",
        "tool_version": "cargo 1.91.0-nightly",
        "timestamp": "2026-01-01T00:00:00Z",
        "raw_log_path": raw_log_path,
        "stdout_summary": "1 passed",
        "stderr_summary": "empty",
        "exit_code": 0,
        "status": "PASS",
        "evidence_kind": "raw-command"
    });

    let manifest = write_manifest(&fixture.dir, &[row])?;
    let (code, stdout, stderr) = run_checker(&fixture, &response_path, &manifest)?;

    try_assert_eq!(
        code,
        1,
        "expected exit 1 for exit_code mismatch, got {}",
        code
    )?;
    let combined = format!("{}{}", stdout, stderr);
    ensure!(
        combined.contains("exit_code: 0"),
        "should report provenance binding for exit_code"
    )?;
    cleanup_test(fixture)?;

    Ok(())
}

#[test]
fn whitespace_only_resolution_rationale_fails()
-> std::result::Result<(), Box<dyn std::error::Error>> {
    let fixture = setup_test("whitespace-rationale")?;
    let children =
        vec![serde_json::json!({"id": "vb-jpq7.1", "status": "closed", "close_reason": "done"})];
    let response_path = write_bd_response(
        &fixture.dir,
        &serde_json::to_string(&children)
            .map_err(|error| format!("fixture operation: {error:?}"))?,
    )?;

    let raw_log_path = format!("{}/raw.log", fixture.dir);
    write_file(
        &raw_log_path,
        &format!(
            "command: cargo test\ncwd: {}\ntimestamp: 2026-01-01T00:00:00Z\nexit_code: 1\nstdout: fail\n",
            fixture.dir
        ),
    )?;

    let row = serde_json::json!({
        "bead_id": "vb-jpq7.1",
        "command": "cargo test",
        "cwd": fixture.dir,
        "commit_sha": "abcdef1",
        "tool_version": "cargo 1.91.0-nightly",
        "timestamp": "2026-01-01T00:00:00Z",
        "raw_log_path": raw_log_path,
        "stdout_summary": "failures",
        "stderr_summary": "empty",
        "exit_code": 1,
        "status": "FAIL",
        "evidence_kind": "raw-command",
        "resolution_kind": "split_followup",
        "resolution_rationale": "  ",
        "split_bead_id": "vb-rud5"
    });

    let manifest = write_manifest(&fixture.dir, &[row])?;
    let (code, stdout, stderr) = run_checker(&fixture, &response_path, &manifest)?;

    try_assert_eq!(
        code,
        1,
        "expected exit 1 for whitespace-only rationale, got {}",
        code
    )?;
    let combined = format!("{}{}", stdout, stderr);
    ensure!(
        combined.contains("resolution_rationale"),
        "should report missing rationale"
    )?;
    cleanup_test(fixture)?;

    Ok(())
}

#[test]
fn duplicate_split_bead_id_fails() -> std::result::Result<(), Box<dyn std::error::Error>> {
    let fixture = setup_test("duplicate-split")?;
    let children = vec![
        serde_json::json!({"id": "vb-jpq7.1", "status": "closed", "close_reason": "done"}),
        serde_json::json!({"id": "vb-jpq7.2", "status": "closed", "close_reason": "done"}),
    ];
    let response_path = write_bd_response(
        &fixture.dir,
        &serde_json::to_string(&children)
            .map_err(|error| format!("fixture operation: {error:?}"))?,
    )?;

    let raw_log_path = format!("{}/raw.log", fixture.dir);
    write_file(
        &raw_log_path,
        &format!(
            "command: cargo test\ncwd: {}\ntimestamp: 2026-01-01T00:00:00Z\nexit_code: 1\nstdout: fail\n",
            fixture.dir
        ),
    )?;

    let row = serde_json::json!({
        "bead_id": "vb-jpq7.1",
        "command": "cargo test",
        "cwd": fixture.dir,
        "commit_sha": "abcdef1",
        "tool_version": "cargo 1.91.0-nightly",
        "timestamp": "2026-01-01T00:00:00Z",
        "raw_log_path": raw_log_path,
        "stdout_summary": "failures",
        "stderr_summary": "empty",
        "exit_code": 1,
        "status": "FAIL",
        "evidence_kind": "raw-command",
        "resolution_kind": "split_followup",
        "resolution_rationale": "fix in followup",
        "split_bead_id": "vb-rud5"
    });

    let row2 = serde_json::json!({
        "bead_id": "vb-jpq7.2",
        "command": "cargo test",
        "cwd": fixture.dir,
        "commit_sha": "abcdef1",
        "tool_version": "cargo 1.91.0-nightly",
        "timestamp": "2026-01-01T00:00:00Z",
        "raw_log_path": raw_log_path,
        "stdout_summary": "failures",
        "stderr_summary": "empty",
        "exit_code": 1,
        "status": "FAIL",
        "evidence_kind": "raw-command",
        "resolution_kind": "split_followup",
        "resolution_rationale": "fix in followup",
        "split_bead_id": "vb-rud5"
    });

    let manifest = write_manifest(&fixture.dir, &[row, row2])?;
    let (code, stdout, stderr) = run_checker(&fixture, &response_path, &manifest)?;

    try_assert_eq!(code, 1, "expected exit 1 for duplicate split, got {}", code)?;
    let combined = format!("{}{}", stdout, stderr);
    ensure!(
        combined.contains("duplicate split_followup"),
        "should report duplicate split"
    )?;
    cleanup_test(fixture)?;

    Ok(())
}

#[test]
fn approved_waiver_passes() -> std::result::Result<(), Box<dyn std::error::Error>> {
    let fixture = setup_test("approved-waiver")?;
    let children =
        vec![serde_json::json!({"id": "vb-jpq7.1", "status": "closed", "close_reason": "done"})];
    let response_path = write_bd_response(
        &fixture.dir,
        &serde_json::to_string(&children)
            .map_err(|error| format!("fixture operation: {error:?}"))?,
    )?;

    let raw_log_path = format!("{}/raw.log", fixture.dir);
    write_file(
        &raw_log_path,
        &format!(
            "command: cargo test\ncwd: {}\ntimestamp: 2026-01-01T00:00:00Z\nexit_code: 1\nstdout: fail\n",
            fixture.dir
        ),
    )?;

    let row = serde_json::json!({
        "bead_id": "vb-jpq7.1",
        "command": "cargo test",
        "cwd": fixture.dir,
        "commit_sha": "abcdef1",
        "tool_version": "cargo 1.91.0-nightly",
        "timestamp": "2026-01-01T00:00:00Z",
        "raw_log_path": raw_log_path,
        "stdout_summary": "failures",
        "stderr_summary": "empty",
        "exit_code": 1,
        "status": "FAIL",
        "evidence_kind": "raw-command",
        "resolution_kind": "approved_waiver",
        "resolution_rationale": "known issue, approved by team lead",
        "waiver_id": "waiver-123"
    });

    let manifest = write_manifest(&fixture.dir, &[row])?;
    let (code, stdout, stderr) = run_checker(&fixture, &response_path, &manifest)?;

    try_assert_eq!(
        code,
        0,
        "approved_waiver should pass. exit: {} stderr: {}",
        code,
        stderr
    )?;
    ensure!(stdout.contains("VB_JPQ7_CLOSURE_EVIDENCE_PASS"))?;
    cleanup_test(fixture)?;

    Ok(())
}

#[test]
fn fail_marker_is_first_stdout_line_on_failure()
-> std::result::Result<(), Box<dyn std::error::Error>> {
    let fixture = setup_test("fail_marker_first_line")?;
    let children =
        vec![serde_json::json!({"id": "vb-jpq7.1", "status": "closed", "close_reason": "done"})];
    let response_path = write_bd_response(
        &fixture.dir,
        &serde_json::to_string(&children)
            .map_err(|error| format!("fixture operation: {error:?}"))?,
    )?;
    write_manifest(&fixture.dir, &[])?;
    let manifest = format!(
        "{}/.beads/vb-jpq7/closure-evidence-manifest.jsonl",
        fixture.dir
    );
    let (code, stdout, _) = run_checker(&fixture, &response_path, &manifest)?;

    try_assert_eq!(code, 1)?;
    let first_line = stdout.lines().next().ok_or("stdout is empty")?;
    ensure!(
        first_line == "VB_JPQ7_CLOSURE_EVIDENCE_FAIL",
        "first stdout line must be EXACTLY VB_JPQ7_CLOSURE_EVIDENCE_FAIL, got: {}",
        first_line
    )?;
    cleanup_test(fixture)?;

    Ok(())
}

#[test]
fn manifest_parse_error_appears_before_validation_errors()
-> std::result::Result<(), Box<dyn std::error::Error>> {
    let fixture = setup_test("parse_error_order")?;
    let children =
        vec![serde_json::json!({"id": "vb-jpq7.1", "status": "closed", "close_reason": "done"})];
    let response_path = write_bd_response(
        &fixture.dir,
        &serde_json::to_string(&children)
            .map_err(|error| format!("fixture operation: {error:?}"))?,
    )?;

    let path = format!(
        "{}/.beads/vb-jpq7/closure-evidence-manifest.jsonl",
        fixture.dir
    );
    write_file(&path, "{not valid json}\n")?;

    let (code, stdout, _) = run_checker(&fixture, &response_path, &path)?;

    try_assert_eq!(code, 1)?;
    let lines: Vec<&str> = stdout.lines().collect();
    let parse_error_idx = lines
        .iter()
        .position(|l| l.contains("invalid JSONL row"))
        .ok_or("parse error diagnostic must be present")?;
    let validation_error_idx = lines
        .iter()
        .position(|l| l.contains("closed child lacks manifest row"))
        .ok_or("validation error diagnostic must be present")?;
    ensure!(
        parse_error_idx < validation_error_idx,
        "parse error must appear before validation error; parse at {}, validation at {}",
        parse_error_idx,
        validation_error_idx
    )?;
    cleanup_test(fixture)?;

    Ok(())
}

#[test]
fn cli_args_parsed_correctly_with_all_options()
-> std::result::Result<(), Box<dyn std::error::Error>> {
    let fixture = setup_test("cli_args_all")?;
    let children =
        vec![serde_json::json!({"id": "vb-jpq7.1", "status": "closed", "close_reason": "done"})];
    let response_path = write_bd_response(
        &fixture.dir,
        &serde_json::to_string(&children)
            .map_err(|error| format!("fixture operation: {error:?}"))?,
    )?;

    let raw_log_path = format!("{}/raw.log", fixture.dir);
    write_file(
        &raw_log_path,
        &format!(
            "command: cargo test\ncwd: {}\ntimestamp: 2026-01-01T00:00:00Z\nexit_code: 0\nstdout: pass\n",
            fixture.dir
        ),
    )?;

    let row = serde_json::json!({
        "bead_id": "vb-jpq7.1",
        "command": "cargo test",
        "cwd": fixture.dir,
        "commit_sha": "abcdef1",
        "tool_version": "cargo 1.91.0-nightly",
        "timestamp": "2026-01-01T00:00:00Z",
        "raw_log_path": raw_log_path,
        "stdout_summary": "1 passed",
        "stderr_summary": "empty",
        "exit_code": 0,
        "status": "PASS",
        "evidence_kind": "raw-command"
    });

    let manifest = write_manifest(&fixture.dir, &[row])?;
    let (code, stdout, stderr) = run_checker(&fixture, &response_path, &manifest)?;

    try_assert_eq!(
        code,
        0,
        "all-args test should pass. exit: {} stderr: {}",
        code,
        stderr
    )?;
    ensure!(stdout.contains("VB_JPQ7_CLOSURE_EVIDENCE_PASS"))?;
    cleanup_test(fixture)?;

    Ok(())
}

#[test]
fn self_test_mode_still_works() -> std::result::Result<(), Box<dyn std::error::Error>> {
    let fixture = setup_test("self_test_mode")?;

    let output = process::Command::new(env!("CARGO_BIN_EXE_closure-evidence"))
        .arg("--self-test")
        .output()
        .map_err(|error| format!("failed to run self-test: {error:?}"))?;

    let exit_code = output.status.code().unwrap_or(-1);
    let stdout = String::from_utf8_lossy(&output.stdout).to_string();

    ensure!(
        exit_code == 0,
        "self-test should exit 0. exit: {} stdout: {} stderr: {}",
        exit_code,
        stdout,
        String::from_utf8_lossy(&output.stderr)
    )?;
    ensure!(stdout.contains("SELF_TEST_PASS"))?;
    cleanup_test(fixture)?;

    Ok(())
}

#[test]
fn unknown_cli_option_fails_with_exit2() -> std::result::Result<(), Box<dyn std::error::Error>> {
    let fixture = setup_test("unknown_option")?;

    let output = process::Command::new(env!("CARGO_BIN_EXE_closure-evidence"))
        .arg("--unknown-flag")
        .output()
        .map_err(|error| format!("failed to run checker: {error:?}"))?;

    let exit_code = output.status.code().unwrap_or(-1);
    let stderr = String::from_utf8_lossy(&output.stderr).to_string();

    try_assert_eq!(
        exit_code,
        2,
        "unknown option should exit 2. exit: {}",
        exit_code
    )?;
    ensure!(stderr.contains("unknown option"))?;
    cleanup_test(fixture)?;

    Ok(())
}

#[test]
fn empty_children_reply_remains_operational_error()
-> std::result::Result<(), Box<dyn std::error::Error>> {
    let fixture = setup_test("empty_bd_list")?;
    let response_path = write_bd_response(&fixture.dir, "[]")?;

    let manifest = write_manifest(&fixture.dir, &[])?;
    let (code, _, stderr) = run_checker(&fixture, &response_path, &manifest)?;

    try_assert_eq!(
        code,
        2,
        "empty bd list should exit 2. exit: {} stderr: {}",
        code,
        stderr
    )?;
    cleanup_test(fixture)?;

    Ok(())
}

#[test]
fn missing_manifest_is_validation_failure_not_crash()
-> std::result::Result<(), Box<dyn std::error::Error>> {
    let fixture = setup_test("missing_manifest")?;
    let children =
        vec![serde_json::json!({"id": "vb-jpq7.1", "status": "closed", "close_reason": "done"})];
    let response_path = write_bd_response(
        &fixture.dir,
        &serde_json::to_string(&children)
            .map_err(|error| format!("fixture operation: {error:?}"))?,
    )?;

    let nonexistent_manifest = format!("{}/nonexistent.jsonl", fixture.dir);
    let (code, stdout, stderr) = run_checker(&fixture, &response_path, &nonexistent_manifest)?;

    try_assert_eq!(
        code,
        1,
        "missing manifest should exit 1. exit: {} stderr: {}",
        code,
        stderr
    )?;
    ensure!(stdout.contains("VB_JPQ7_CLOSURE_EVIDENCE_FAIL"))?;
    ensure!(
        stdout.contains("cannot read manifest") || stdout.contains("manifest"),
        "should report manifest issue in output"
    )?;
    cleanup_test(fixture)?;

    Ok(())
}

#[test]
fn split_followup_with_resolution_passes() -> std::result::Result<(), Box<dyn std::error::Error>> {
    let fixture = setup_test("split_followup")?;
    let children = vec![
        serde_json::json!({"id": "vb-jpq7.1", "status": "closed", "close_reason": "done"}),
        serde_json::json!({"id": "vb-jpq7.1.1", "status": "open"}),
    ];
    let response_path = write_bd_response(
        &fixture.dir,
        &serde_json::to_string(&children)
            .map_err(|error| format!("fixture operation: {error:?}"))?,
    )?;

    let raw_log_path = format!("{}/raw.log", fixture.dir);
    write_file(
        &raw_log_path,
        &format!(
            "command: cargo test\ncwd: {}\ntimestamp: 2026-01-01T00:00:00Z\nexit_code: 1\nstdout: fail\n",
            fixture.dir
        ),
    )?;

    let row = serde_json::json!({
        "bead_id": "vb-jpq7.1",
        "command": "cargo test",
        "cwd": fixture.dir,
        "commit_sha": "abcdef1",
        "tool_version": "cargo 1.91.0-nightly",
        "timestamp": "2026-01-01T00:00:00Z",
        "raw_log_path": raw_log_path,
        "stdout_summary": "1 failed",
        "stderr_summary": "empty",
        "exit_code": 1,
        "status": "FAIL",
        "evidence_kind": "raw-command",
        "resolution_kind": "split_followup",
        "resolution_rationale": "split into followup bead",
        "split_bead_id": "vb-jpq7.1.1"
    });

    let manifest = write_manifest(&fixture.dir, &[row])?;
    let (code, stdout, stderr) = run_checker(&fixture, &response_path, &manifest)?;

    try_assert_eq!(
        code,
        0,
        "split followup should pass. exit: {} stderr: {}",
        code,
        stderr
    )?;
    ensure!(stdout.contains("VB_JPQ7_CLOSURE_EVIDENCE_PASS"))?;
    cleanup_test(fixture)?;

    Ok(())
}

#[test]
fn nonzero_exit_without_resolution_fails() -> std::result::Result<(), Box<dyn std::error::Error>> {
    let fixture = setup_test("nonzero_no_resolution")?;
    let children =
        vec![serde_json::json!({"id": "vb-jpq7.1", "status": "closed", "close_reason": "done"})];
    let response_path = write_bd_response(
        &fixture.dir,
        &serde_json::to_string(&children)
            .map_err(|error| format!("fixture operation: {error:?}"))?,
    )?;

    let raw_log_path = format!("{}/raw.log", fixture.dir);
    write_file(
        &raw_log_path,
        &format!(
            "command: cargo test\ncwd: {}\ntimestamp: 2026-01-01T00:00:00Z\nexit_code: 1\nstdout: fail\n",
            fixture.dir
        ),
    )?;

    let row = serde_json::json!({
        "bead_id": "vb-jpq7.1",
        "command": "cargo test",
        "cwd": fixture.dir,
        "commit_sha": "abcdef1",
        "tool_version": "cargo 1.91.0-nightly",
        "timestamp": "2026-01-01T00:00:00Z",
        "raw_log_path": raw_log_path,
        "stdout_summary": "1 failed",
        "stderr_summary": "empty",
        "exit_code": 1,
        "status": "FAIL",
        "evidence_kind": "raw-command"
    });

    let manifest = write_manifest(&fixture.dir, &[row])?;
    let (code, _, _) = run_checker(&fixture, &response_path, &manifest)?;

    try_assert_eq!(
        code,
        1,
        "nonzero without resolution should fail. exit: {}",
        code
    )?;
    cleanup_test(fixture)?;

    Ok(())
}

#[test]
fn help_flag_shows_usage() -> std::result::Result<(), Box<dyn std::error::Error>> {
    let output = process::Command::new(env!("CARGO_BIN_EXE_closure-evidence"))
        .arg("--help")
        .output()
        .map_err(|error| format!("failed to run --help: {error:?}"))?;

    let exit_code = output.status.code().unwrap_or(-1);
    let stdout = String::from_utf8_lossy(&output.stdout).to_string();

    try_assert_eq!(exit_code, 0, "help should exit 0")?;
    ensure!(stdout.contains("--parent"), "help should mention --parent")?;
    ensure!(
        stdout.contains("--manifest"),
        "help should mention --manifest"
    )?;
    ensure!(
        stdout.contains("--bd-workdir"),
        "help should mention --bd-workdir"
    )?;
    ensure!(
        stdout.contains("--self-test"),
        "help should mention --self-test"
    )?;

    Ok(())
}

#[test]
fn short_help_flag_shows_usage() -> std::result::Result<(), Box<dyn std::error::Error>> {
    let output = process::Command::new(env!("CARGO_BIN_EXE_closure-evidence"))
        .arg("-h")
        .output()
        .map_err(|error| format!("failed to run -h: {error:?}"))?;

    let exit_code = output.status.code().unwrap_or(-1);
    let stdout = String::from_utf8_lossy(&output.stdout).to_string();

    try_assert_eq!(exit_code, 0, "short help should exit 0")?;
    ensure!(stdout.contains("usage"), "short help should show usage")?;

    Ok(())
}

#[test]
fn option_equals_form_is_accepted() -> std::result::Result<(), Box<dyn std::error::Error>> {
    let fixture = setup_test("option_equals")?;
    let children =
        vec![serde_json::json!({"id": "vb-jpq7.1", "status": "closed", "close_reason": "done"})];
    let response_path = write_bd_response(
        &fixture.dir,
        &serde_json::to_string(&children)
            .map_err(|error| format!("fixture operation: {error:?}"))?,
    )?;

    let raw_log_path = format!("{}/raw.log", fixture.dir);
    write_file(
        &raw_log_path,
        &format!(
            "command: cargo test\ncwd: {}\ntimestamp: 2026-01-01T00:00:00Z\nexit_code: 0\nstdout: pass\n",
            fixture.dir
        ),
    )?;

    let row = serde_json::json!({
        "bead_id": "vb-jpq7.1",
        "command": "cargo test",
        "cwd": fixture.dir,
        "commit_sha": "abcdef1",
        "tool_version": "cargo 1.91.0-nightly",
        "timestamp": "2026-01-01T00:00:00Z",
        "raw_log_path": raw_log_path,
        "stdout_summary": "1 passed",
        "stderr_summary": "empty",
        "exit_code": 0,
        "status": "PASS",
        "evidence_kind": "raw-command"
    });

    let manifest = write_manifest(&fixture.dir, &[row])?;
    let manifest_arg = format!("--manifest={}", manifest);

    let cwd_capture = format!("{}/bd-cwd.txt", fixture.dir);
    let args_capture = format!("{}/bd-args.txt", fixture.dir);
    write_file(&args_capture, "")?;

    let output = process::Command::new(env!("CARGO_BIN_EXE_closure-evidence"))
        .arg("--parent=vb-jpq7")
        .arg(&manifest_arg)
        .arg(format!("--bd-workdir={}", fixture.dir))
        .env("PATH", &fixture.bin_dir)
        .env("BD_RESPONSE", &response_path)
        .env("BD_CWD_CAPTURE", &cwd_capture)
        .env("BD_ARGS_CAPTURE", &args_capture)
        .output()
        .map_err(|error| format!("failed to run checker with --option=value: {error:?}"))?;

    let exit_code = output.status.code().unwrap_or(-1);
    let stdout = String::from_utf8_lossy(&output.stdout).to_string();
    try_assert_eq!(
        exit_code,
        0,
        "option equals form should pass. exit: {} stderr: {}",
        exit_code,
        String::from_utf8_lossy(&output.stderr)
    )?;
    ensure!(stdout.contains("VB_JPQ7_CLOSURE_EVIDENCE_PASS"))?;
    cleanup_test(fixture)?;

    Ok(())
}

#[test]
fn args_os_non_utf8_does_not_panic() -> std::result::Result<(), Box<dyn std::error::Error>> {
    use std::ffi::OsString;
    use std::os::unix::ffi::OsStringExt;

    let non_utf8 = OsString::from_vec(vec![0xff, 0xfe]);

    let result = process::Command::new(env!("CARGO_BIN_EXE_closure-evidence"))
        .arg("--parent")
        .arg(non_utf8)
        .output()
        .map_err(|error| format!("failed to run checker with non-UTF-8 arg: {error:?}"))?;

    let exit_code = result.status.code().unwrap_or(-1);
    let stderr = String::from_utf8_lossy(&result.stderr).to_string();
    let stdout = String::from_utf8_lossy(&result.stdout).to_string();

    try_assert_eq!(
        exit_code,
        2,
        "non-UTF-8 args should exit 2; got exit {} stderr: {}",
        exit_code,
        stderr
    )?;
    ensure!(
        stderr.contains("non-UTF-8 argument"),
        "should report non-UTF-8 argument; stderr: {}",
        stderr
    )?;
    ensure!(
        !stderr.contains("panic"),
        "should not panic; stderr: {}",
        stderr
    )?;
    ensure!(stdout.is_empty(), "stdout should be empty; got: {}", stdout)?;

    Ok(())
}

#[test]
fn help_output_to_full_device_fails_nonzero() -> std::result::Result<(), Box<dyn std::error::Error>>
{
    let full = fs::File::create("/dev/full")
        .map_err(|error| format!("failed to open /dev/full: {error:?}"))?;
    let output = process::Command::new(env!("CARGO_BIN_EXE_closure-evidence"))
        .arg("--help")
        .stdout(full)
        .output()
        .map_err(|error| format!("failed to run --help with /dev/full: {error:?}"))?;

    let exit_code = output.status.code().unwrap_or(-1);
    try_assert_ne!(
        exit_code,
        0,
        "help to full device must exit nonzero; got exit 0"
    )?;

    Ok(())
}

#[test]
fn compact_collapse_multiline_tabbed_stderr() -> std::result::Result<(), Box<dyn std::error::Error>>
{
    let fixture = setup_test("compact_test")?;
    let bin_dir = fixture.bin_dir.clone();
    let bd_path = format!("{}/bd", bin_dir);
    let script = format!(
        "#!/bin/sh\nprintf '\\n\\t%s\\t\\n%s\\n' '{}' '{}' >&2\nexit 1\n",
        "λ".repeat(300),
        "β".repeat(250),
    );
    fs::write(&bd_path, script).map_err(|error| format!("failed to write bd script: {error:?}"))?;
    fs::set_permissions(&bd_path, PermissionsExt::from_mode(0o755))
        .map_err(|error| format!("failed to make bd executable: {error:?}"))?;

    let children =
        vec![serde_json::json!({"id": "vb-jpq7.1", "status": "closed", "close_reason": "done"})];
    let response_path = write_bd_response(
        &fixture.dir,
        &serde_json::to_string(&children)
            .map_err(|error| format!("fixture operation: {error:?}"))?,
    )?;

    write_manifest(&fixture.dir, &[])?;
    let manifest = format!(
        "{}/.beads/vb-jpq7/closure-evidence-manifest.jsonl",
        fixture.dir
    );

    let output = process::Command::new(env!("CARGO_BIN_EXE_closure-evidence"))
        .arg("--parent")
        .arg("vb-jpq7")
        .arg("--manifest")
        .arg(&manifest)
        .arg("--bd-workdir")
        .arg(&fixture.dir)
        .env("PATH", &bin_dir)
        .env("BD_RESPONSE", &response_path)
        .output()
        .map_err(|error| format!("failed to run checker: {error:?}"))?;

    let exit_code = output.status.code().unwrap_or(-1);
    let stderr = String::from_utf8_lossy(&output.stderr).to_string();

    try_assert_eq!(exit_code, 2, "bd nonzero exit should cause exit 2")?;
    try_assert_eq!(
        stderr,
        format!(
            "CHECK FAILED: bd list failed exit=1 stderr={} {}\n",
            "λ".repeat(300),
            "β".repeat(199),
        )
    )?;
    cleanup_test(fixture)?;

    Ok(())
}

fn argument_fixture(
    fixture: &TestFixture,
) -> std::result::Result<(String, String), Box<dyn std::error::Error>> {
    let raw = format!("{}/argument.log", fixture.dir);
    write_file(
        &raw,
        &format!(
            "command: cargo test\ncwd: {}\ntimestamp: 2026-01-01T00:00:00Z\nexit_code: 0\n",
            fixture.dir,
        ),
    )?;
    let row = serde_json::json!({
        "bead_id": "vb-jpq7.1", "command": "cargo test", "cwd": fixture.dir,
        "commit_sha": "abcdef1", "tool_version": "cargo fixture",
        "timestamp": "2026-01-01T00:00:00Z", "raw_log_path": raw,
        "stdout_summary": "passed", "stderr_summary": "empty", "exit_code": 0,
        "status": "PASS", "evidence_kind": "raw-command",
    });
    let children = serde_json::json!([
        {"id": "vb-jpq7.1", "status": "closed", "close_reason": "done"}
    ]);
    Ok((
        write_bd_response(&fixture.dir, &children.to_string())?,
        write_manifest(&fixture.dir, &[row])?,
    ))
}

fn argument_command(
    fixture: &TestFixture,
    args: &[&str],
) -> std::result::Result<process::Output, Box<dyn std::error::Error>> {
    let (response, manifest) = argument_fixture(fixture)?;
    Ok(
        process::Command::new(env!("CARGO_BIN_EXE_closure-evidence"))
            .current_dir(&fixture.dir)
            .args(args)
            .args(["--manifest", &manifest, "--bd-workdir", &fixture.dir])
            .env("PATH", &fixture.bin_dir)
            .env("BD_RESPONSE", response)
            .env("BD_CWD_CAPTURE", format!("{}/argument-bd-cwd", fixture.dir))
            .env(
                "BD_ARGS_CAPTURE",
                format!("{}/argument-bd-args", fixture.dir),
            )
            .output()
            .map_err(|error| format!("checker invocation: {error:?}"))?,
    )
}

#[test]
fn option_tokens_are_missing_values_before_any_bd_call()
-> std::result::Result<(), Box<dyn std::error::Error>> {
    for option in ["--parent", "--manifest", "--bd-workdir"] {
        for token in ["--self-test", "--unknown", "--"] {
            let fixture = setup_test(&format!("missing-value-{option}-{token}"))?;
            let output = argument_command(&fixture, &[option, token])?;
            try_assert_eq!(output.status.code(), Some(2), "{option} {token}")?;
            try_assert_eq!(output.stdout, b"")?;
            try_assert_eq!(
                String::from_utf8(output.stderr)
                    .map_err(|error| format!("UTF-8 stderr: {error:?}"))?,
                format!("CHECK FAILED: {option} requires a value\n")
            )?;
            ensure!(!std::path::Path::new(&format!("{}/argument-bd-args", fixture.dir)).exists())?;
            cleanup_test(fixture)?;
        }
    }

    Ok(())
}

#[test]
fn literal_and_negative_option_values_preserve_their_bd_argument()
-> std::result::Result<(), Box<dyn std::error::Error>> {
    let cases: &[(&[&str], &str)] = &[
        (&["--parent", "vb-jpq7"], "vb-jpq7"),
        (&["--parent", "-"], "-"),
        (&["--parent", "-1e3"], "-1e3"),
        (&["--parent", "-.5"], "-.5"),
        (
            &["--parent", "--literal with space"],
            "--literal with space",
        ),
        (&["--parent=--self-test"], "--self-test"),
    ];
    for (index, &(args, parent)) in cases.iter().enumerate() {
        let fixture = setup_test(&format!("literal-value-{index}"))?;
        let output = argument_command(&fixture, args)?;
        try_assert_eq!(output.status.code(), Some(0))?;
        try_assert_eq!(
            output.stdout,
            b"VB_JPQ7_CLOSURE_EVIDENCE_PASS closed_children=1\n"
        )?;
        try_assert_eq!(output.stderr, b"")?;
        let captured = fs::read_to_string(format!("{}/argument-bd-args", fixture.dir))
            .map_err(|error| format!("bd args: {error:?}"))?;
        try_assert_eq!(
            captured.lines().collect::<Vec<_>>(),
            [
                "list", "--parent", parent, "--status", "all", "--json", "-n", "0"
            ]
        )?;
        cleanup_test(fixture)?;
    }

    Ok(())
}
