#![forbid(unsafe_code)]

use velvet_ballistics_workspace_tests::ensure;

use std::path::PathBuf;
use std::process::{Command, Output};
use tempfile::TempDir;

fn vb_binary() -> Result<PathBuf, Box<dyn std::error::Error>> {
    if let Some(path) = std::env::var_os("CARGO_BIN_EXE_velvet-ballistics") {
        return Ok(PathBuf::from(path));
    }
    // The workspace test lives in <profile>/deps, even with a custom target
    // directory or a target triple. Use the binary built for that profile.
    let test = std::env::current_exe()?;
    let profile = test
        .parent()
        .and_then(std::path::Path::parent)
        .ok_or("test executable is missing its Cargo profile directory")?;
    Ok(profile.join(format!("velvet-ballistics{}", std::env::consts::EXE_SUFFIX)))
}

fn run_vb_internal(args: &[&str]) -> Result<(Output, TempDir), Box<dyn std::error::Error>> {
    let binary = vb_binary()?;
    let absolute_binary = std::fs::canonicalize(&binary)?;

    let tmp_dir = TempDir::new()?;

    let mut cmd = Command::new(absolute_binary);
    cmd.current_dir(tmp_dir.path());
    cmd.args(args);
    let output = cmd.output()?;

    Ok((output, tmp_dir))
}

fn run_vb(args: &[&str]) -> Result<Output, Box<dyn std::error::Error>> {
    Ok(run_vb_internal(args)?.0)
}

/// The command succeeded and printed what it is for on its standard output.
fn require_printed(output: &Output, expected: &str) -> Result<(), Box<dyn std::error::Error>> {
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    ensure!(
        output.status.success() && stdout.contains(expected),
        "expected {expected:?}, got {:?}\nstdout: {stdout}\nstderr: {stderr}",
        output.status.code()
    )?;
    Ok(())
}

#[test]
fn cli_help_command_succeeds() -> Result<(), Box<dyn std::error::Error>> {
    let output = run_vb(&["help"])?;
    ensure!(
        output.status.success(),
        "help command should succeed, but got exit code {:?}\nstderr: {}",
        output.status.code(),
        String::from_utf8_lossy(&output.stderr)
    )?;
    let stdout = String::from_utf8_lossy(&output.stdout);
    ensure!(
        stdout.contains("velvet-ballistics") && stdout.contains("commands:"),
        "help output should contain command list: {}",
        stdout
    )?;
    Ok(())
}

#[test]
fn cli_version_command_succeeds() -> Result<(), Box<dyn std::error::Error>> {
    let output = run_vb(&["version"])?;
    ensure!(output.status.success(), "version command should succeed")?;
    let stdout = String::from_utf8_lossy(&output.stdout);
    ensure!(
        stdout.contains("velvet-ballistics"),
        "version output should contain package name: {}",
        stdout
    )?;
    Ok(())
}

#[test]
fn cli_no_command_shows_help() -> Result<(), Box<dyn std::error::Error>> {
    let output = run_vb(&[])?;
    ensure!(
        output.status.code() == Some(2) && output.stdout.is_empty(),
        "no command is a usage error: {output:?}"
    )?;
    let stderr = String::from_utf8_lossy(&output.stderr);
    ensure!(stderr.contains("commands:"), "help expected: {stderr}")?;
    Ok(())
}

#[test]
fn cli_unknown_command_returns_nonzero() -> Result<(), Box<dyn std::error::Error>> {
    let output = run_vb(&["foobar"])?;
    ensure!(!output.status.success(), "unknown command should fail")?;
    let stderr = String::from_utf8_lossy(&output.stderr);
    ensure!(
        stderr.contains("unknown command") || stderr.contains("help"),
        "error output should mention unknown command or help: {}",
        stderr
    )?;
    Ok(())
}

#[test]
fn cli_version_short_flag_succeeds() -> Result<(), Box<dyn std::error::Error>> {
    let output = run_vb(&["--version"])?;
    ensure!(output.status.success(), "--version flag should succeed")?;
    Ok(())
}

#[test]
fn cli_version_v_flag_succeeds() -> Result<(), Box<dyn std::error::Error>> {
    let output = run_vb(&["-V"])?;
    ensure!(output.status.success(), "-V flag should succeed")?;
    Ok(())
}

#[test]
fn cli_help_short_flag_succeeds() -> Result<(), Box<dyn std::error::Error>> {
    let output = run_vb(&["--help"])?;
    ensure!(output.status.success(), "--help flag should succeed")?;
    Ok(())
}

#[test]
fn cli_help_h_flag_succeeds() -> Result<(), Box<dyn std::error::Error>> {
    let output = run_vb(&["-h"])?;
    ensure!(output.status.success(), "-h flag should succeed")?;
    Ok(())
}

mod run_command {
    use velvet_ballistics_workspace_tests::ensure;

    use super::*;

    #[test]
    fn cli_run_without_args_fails() -> Result<(), Box<dyn std::error::Error>> {
        let output = run_vb(&["run"])?;
        ensure!(!output.status.success(), "run without args should fail")?;
        Ok(())
    }

    #[test]
    fn cli_run_missing_input_bin_fails() -> Result<(), Box<dyn std::error::Error>> {
        let output = run_vb(&["run", "workflow.yaml", "--durability", "none"])?;
        ensure!(
            !output.status.success(),
            "run missing --input-bin should fail"
        )?;
        Ok(())
    }

    #[test]
    fn cli_run_missing_durability_fails() -> Result<(), Box<dyn std::error::Error>> {
        let output = run_vb(&["run", "workflow.yaml", "--input-bin", "input.bin"])?;
        ensure!(
            !output.status.success(),
            "run missing --durability should fail"
        )?;
        Ok(())
    }

    #[test]
    fn cli_run_durability_none_without_db_succeeds() -> Result<(), Box<dyn std::error::Error>> {
        let output = run_vb(&[
            "run",
            "workflow.yaml",
            "--input-bin",
            "input.bin",
            "--durability",
            "none",
        ])?;
        let stderr = String::from_utf8_lossy(&output.stderr);
        ensure!(
            !stderr.contains("missing argument: --db"),
            "durability=none should not require --db: {}",
            stderr
        )?;
        Ok(())
    }

    #[test]
    fn cli_run_durability_journaled_requires_db() -> Result<(), Box<dyn std::error::Error>> {
        let output = run_vb(&[
            "run",
            "workflow.yaml",
            "--input-bin",
            "input.bin",
            "--durability",
            "journaled",
        ])?;
        ensure!(
            !output.status.success(),
            "run with journaled durability without --db should fail"
        )?;
        let stderr = String::from_utf8_lossy(&output.stderr);
        ensure!(
            stderr.contains("missing argument: --db") || stderr.contains("--db"),
            "should report missing --db: {}",
            stderr
        )?;
        Ok(())
    }

    #[test]
    fn cli_run_durability_strict_requires_db() -> Result<(), Box<dyn std::error::Error>> {
        let output = run_vb(&[
            "run",
            "workflow.yaml",
            "--input-bin",
            "input.bin",
            "--durability",
            "strict",
        ])?;
        ensure!(
            !output.status.success(),
            "run with strict durability without --db should fail"
        )?;
        let stderr = String::from_utf8_lossy(&output.stderr);
        ensure!(
            stderr.contains("missing argument: --db") || stderr.contains("--db"),
            "should report missing --db: {}",
            stderr
        )?;
        Ok(())
    }

    #[test]
    fn cli_run_durability_journaled_with_db_passes_arg_parsing()
    -> Result<(), Box<dyn std::error::Error>> {
        let output = run_vb(&[
            "run",
            "workflow.yaml",
            "--input-bin",
            "input.bin",
            "--durability",
            "journaled",
            "--db",
            "journal-db",
        ])?;
        let stderr = String::from_utf8_lossy(&output.stderr);
        ensure!(
            !stderr.contains("missing argument"),
            "should not fail on missing args: {}",
            stderr
        )?;
        Ok(())
    }

    #[test]
    fn cli_run_invalid_durability_mode_fails() -> Result<(), Box<dyn std::error::Error>> {
        let output = run_vb(&[
            "run",
            "workflow.yaml",
            "--input-bin",
            "input.bin",
            "--durability",
            "invalid-mode",
        ])?;
        ensure!(
            !output.status.success(),
            "run with invalid durability should fail"
        )?;
        let stderr = String::from_utf8_lossy(&output.stderr);
        ensure!(
            stderr.contains("unknown durability mode") || stderr.contains("invalid-mode"),
            "should report invalid durability mode: {}",
            stderr
        )?;
        Ok(())
    }

    #[test]
    fn cli_run_step_requires_step_input() -> Result<(), Box<dyn std::error::Error>> {
        let output = run_vb(&[
            "run",
            "workflow.yaml",
            "--input-bin",
            "input.bin",
            "--durability",
            "none",
            "--step",
            "5",
        ])?;
        ensure!(
            !output.status.success(),
            "run with --step but no --step-input should fail"
        )?;
        let stderr = String::from_utf8_lossy(&output.stderr);
        ensure!(
            stderr.contains("missing argument") || stderr.contains("--step-input"),
            "should report missing --step-input: {}",
            stderr
        )?;
        Ok(())
    }

    #[test]
    fn cli_run_with_step_flags_passes_arg_parsing() -> Result<(), Box<dyn std::error::Error>> {
        let output = run_vb(&[
            "run",
            "workflow.yaml",
            "--input-bin",
            "input.bin",
            "--durability",
            "none",
            "--step",
            "3",
            "--step-input",
            "step-data.bin",
        ])?;
        let stderr = String::from_utf8_lossy(&output.stderr);
        ensure!(
            !stderr.contains("missing argument: --step"),
            "should not fail on step args: {}",
            stderr
        )?;
        Ok(())
    }
}

mod validate_command {
    use velvet_ballistics_workspace_tests::ensure;

    use super::*;

    #[test]
    fn cli_validate_without_workflow_fails() -> Result<(), Box<dyn std::error::Error>> {
        let output = run_vb(&["validate"])?;
        ensure!(
            !output.status.success(),
            "validate without workflow should fail"
        )?;
        Ok(())
    }

    #[test]
    fn cli_validate_nonexistent_file_fails() -> Result<(), Box<dyn std::error::Error>> {
        let output = run_vb(&["validate", "nonexistent-file.yaml"])?;
        ensure!(
            !output.status.success(),
            "validate nonexistent file should fail"
        )?;
        let stderr = String::from_utf8_lossy(&output.stderr);
        ensure!(
            stderr.contains("error reading") || stderr.contains("nonexistent"),
            "should report file error: {}",
            stderr
        )?;
        Ok(())
    }
}

mod compile_command {
    use velvet_ballistics_workspace_tests::ensure;

    use super::*;

    #[test]
    fn cli_compile_without_args_fails() -> Result<(), Box<dyn std::error::Error>> {
        let output = run_vb(&["compile"])?;
        ensure!(!output.status.success(), "compile without args should fail")?;
        Ok(())
    }

    #[test]
    fn cli_compile_missing_emit_fails() -> Result<(), Box<dyn std::error::Error>> {
        let output = run_vb(&["compile", "workflow.yaml", "--out", "output.vbir"])?;
        ensure!(
            !output.status.success(),
            "compile missing --emit should fail"
        )?;
        let stderr = String::from_utf8_lossy(&output.stderr);
        ensure!(
            stderr.contains("missing argument") || stderr.contains("--emit"),
            "should report missing --emit: {}",
            stderr
        )?;
        Ok(())
    }

    #[test]
    fn cli_compile_missing_out_fails() -> Result<(), Box<dyn std::error::Error>> {
        let output = run_vb(&["compile", "workflow.yaml", "--emit", "ir"])?;
        ensure!(
            !output.status.success(),
            "compile missing --out should fail"
        )?;
        let stderr = String::from_utf8_lossy(&output.stderr);
        ensure!(
            stderr.contains("missing argument") || stderr.contains("--out"),
            "should report missing --out: {}",
            stderr
        )?;
        Ok(())
    }

    #[test]
    fn cli_compile_unknown_emit_fails() -> Result<(), Box<dyn std::error::Error>> {
        let output = run_vb(&[
            "compile",
            "workflow.yaml",
            "--emit",
            "wasm",
            "--out",
            "output.vbir",
        ])?;
        ensure!(
            !output.status.success(),
            "compile with unknown emit target should fail"
        )?;
        let stderr = String::from_utf8_lossy(&output.stderr);
        ensure!(
            stderr.contains("unknown emit target") || stderr.contains("wasm"),
            "should report unknown emit target: {}",
            stderr
        )?;
        Ok(())
    }
}

mod verify_command {
    use velvet_ballistics_workspace_tests::ensure;

    use super::*;

    #[test]
    fn cli_verify_without_workflow_fails() -> Result<(), Box<dyn std::error::Error>> {
        let output = run_vb(&["verify"])?;
        ensure!(
            !output.status.success(),
            "verify without workflow should fail"
        )?;
        Ok(())
    }

    #[test]
    fn cli_verify_unknown_profile_fails() -> Result<(), Box<dyn std::error::Error>> {
        let output = run_vb(&["verify", "workflow.yaml", "--profile", "thorough"])?;
        ensure!(
            !output.status.success(),
            "verify with unknown profile should fail"
        )?;
        let stderr = String::from_utf8_lossy(&output.stderr);
        ensure!(
            stderr.contains("unknown verify profile") || stderr.contains("thorough"),
            "should report unknown profile: {}",
            stderr
        )?;
        Ok(())
    }
}

mod lifecycle_commands {
    use velvet_ballistics_workspace_tests::ensure;

    use super::*;

    #[test]
    fn cli_cancel_without_run_id_fails() -> Result<(), Box<dyn std::error::Error>> {
        let output = run_vb(&["cancel"])?;
        ensure!(
            !output.status.success(),
            "cancel without run_id should fail"
        )?;
        Ok(())
    }

    #[test]
    fn cli_cancel_without_db_fails() -> Result<(), Box<dyn std::error::Error>> {
        let output = run_vb(&["cancel", "42"])?;
        ensure!(!output.status.success(), "cancel without --db should fail")?;
        let stderr = String::from_utf8_lossy(&output.stderr);
        ensure!(
            stderr.contains("missing argument") || stderr.contains("--db"),
            "should report missing --db: {}",
            stderr
        )?;
        Ok(())
    }

    #[test]
    fn cli_cancel_reason_too_long_fails() -> Result<(), Box<dyn std::error::Error>> {
        let long_reason = "a".repeat(257);
        let output = run_vb(&[
            "cancel",
            "42",
            "--db",
            "journal-db",
            "--reason",
            &long_reason,
        ])?;
        ensure!(
            !output.status.success(),
            "cancel with reason > 256 chars should fail"
        )?;
        let stderr = String::from_utf8_lossy(&output.stderr);
        ensure!(
            stderr.contains("256") || stderr.contains("reason"),
            "should report reason length error: {}",
            stderr
        )?;
        Ok(())
    }

    #[test]
    fn cli_retry_without_run_id_fails() -> Result<(), Box<dyn std::error::Error>> {
        let output = run_vb(&["retry"])?;
        ensure!(!output.status.success(), "retry without run_id should fail")?;
        Ok(())
    }

    #[test]
    fn cli_retry_without_db_fails() -> Result<(), Box<dyn std::error::Error>> {
        let output = run_vb(&["retry", "42"])?;
        ensure!(!output.status.success(), "retry without --db should fail")?;
        Ok(())
    }

    #[test]
    fn cli_resume_without_run_id_fails() -> Result<(), Box<dyn std::error::Error>> {
        let output = run_vb(&["resume"])?;
        ensure!(
            !output.status.success(),
            "resume without run_id should fail"
        )?;
        Ok(())
    }

    #[test]
    fn cli_resume_without_db_fails() -> Result<(), Box<dyn std::error::Error>> {
        let output = run_vb(&["resume", "42"])?;
        ensure!(!output.status.success(), "resume without --db should fail")?;
        Ok(())
    }
}

mod answer_command {
    use velvet_ballistics_workspace_tests::{ensure, try_assert_eq};

    use super::*;

    #[test]
    fn cli_answer_without_args_fails() -> Result<(), Box<dyn std::error::Error>> {
        let output = run_vb(&["answer"])?;
        ensure!(!output.status.success(), "answer without args should fail")?;
        Ok(())
    }

    #[test]
    fn cli_answer_without_boundary_sequence_fails_before_connecting()
    -> Result<(), Box<dyn std::error::Error>> {
        let output = run_vb(&[
            "answer",
            "42",
            "--slot",
            "3",
            "--value",
            "value.bin",
            "--db",
            "journal-db",
        ])?;
        try_assert_eq!(output.status.code(), Some(2))?;
        ensure!(output.stdout.is_empty())?;
        let stderr = String::from_utf8_lossy(&output.stderr);
        ensure!(stderr.starts_with("missing argument: --boundary-seq\n\n"))?;
        Ok(())
    }

    #[test]
    fn cli_answer_rejects_legacy_step_selector() -> Result<(), Box<dyn std::error::Error>> {
        let output = run_vb(&[
            "answer",
            "42",
            "--step",
            "3",
            "--value-file",
            "value.bin",
            "--db",
            "journal-db",
        ])?;
        try_assert_eq!(output.status.code(), Some(2))?;
        ensure!(output.stdout.is_empty())?;
        let stderr = String::from_utf8_lossy(&output.stderr);
        ensure!(
            stderr.starts_with("unknown flag for answer: --step\n\n"),
            "should reject the legacy selector: {}",
            stderr
        )?;
        Ok(())
    }
}

mod trace_command {
    use velvet_ballistics_workspace_tests::ensure;

    use super::*;

    #[test]
    fn cli_trace_without_run_id_fails() -> Result<(), Box<dyn std::error::Error>> {
        let output = run_vb(&["trace"])?;
        ensure!(!output.status.success(), "trace without run_id should fail")?;
        Ok(())
    }

    #[test]
    fn cli_trace_without_db_fails() -> Result<(), Box<dyn std::error::Error>> {
        let output = run_vb(&["trace", "7"])?;
        ensure!(!output.status.success(), "trace without --db should fail")?;
        Ok(())
    }

    #[test]
    fn cli_trace_unknown_filter_fails() -> Result<(), Box<dyn std::error::Error>> {
        let output = run_vb(&[
            "trace",
            "7",
            "--db",
            "journal-db",
            "--unknown-flag",
            "value",
        ])?;
        ensure!(
            !output.status.success(),
            "trace with unknown filter should fail"
        )?;
        let stderr = String::from_utf8_lossy(&output.stderr);
        ensure!(
            stderr.contains("unknown") || stderr.contains("trace"),
            "should report unknown flag: {}",
            stderr
        )?;
        Ok(())
    }
}

mod diff_command {
    use velvet_ballistics_workspace_tests::ensure;

    use super::*;

    #[test]
    fn cli_diff_without_both_run_ids_fails() -> Result<(), Box<dyn std::error::Error>> {
        let output = run_vb(&["diff", "1"])?;
        ensure!(
            !output.status.success(),
            "diff with only one run_id should fail"
        )?;
        Ok(())
    }

    #[test]
    fn cli_diff_without_db_fails() -> Result<(), Box<dyn std::error::Error>> {
        let output = run_vb(&["diff", "1", "2"])?;
        ensure!(!output.status.success(), "diff without --db should fail")?;
        Ok(())
    }
}

mod workflow_commands {
    use velvet_ballistics_workspace_tests::ensure;

    use super::*;

    #[test]
    fn cli_simulate_without_workflow_fails() -> Result<(), Box<dyn std::error::Error>> {
        let output = run_vb(&["simulate"])?;
        ensure!(
            !output.status.success(),
            "simulate without workflow should fail"
        )?;
        Ok(())
    }

    #[test]
    fn cli_graph_without_workflow_fails() -> Result<(), Box<dyn std::error::Error>> {
        let output = run_vb(&["graph"])?;
        ensure!(
            !output.status.success(),
            "graph without workflow should fail"
        )?;
        Ok(())
    }

    #[test]
    fn cli_explain_without_workflow_fails() -> Result<(), Box<dyn std::error::Error>> {
        let output = run_vb(&["explain"])?;
        ensure!(
            !output.status.success(),
            "explain without workflow should fail"
        )?;
        Ok(())
    }

    #[test]
    fn cli_bench_run_without_workflow_fails() -> Result<(), Box<dyn std::error::Error>> {
        let output = run_vb(&["bench-run"])?;
        ensure!(
            !output.status.success(),
            "bench-run without workflow should fail"
        )?;
        Ok(())
    }
}

mod doctor_command {
    use velvet_ballistics_workspace_tests::ensure;

    use super::*;

    #[test]
    fn cli_doctor_without_db_runs() -> Result<(), Box<dyn std::error::Error>> {
        let output = run_vb(&["doctor"])?;
        require_printed(&output, "doctor:")?;
        let stderr = String::from_utf8_lossy(&output.stderr);
        ensure!(
            !stderr.contains("missing argument: --db"),
            "doctor should not require --db: {}",
            stderr
        )?;
        Ok(())
    }

    #[test]
    fn cli_doctor_with_relative_db_no_source_tree_artifacts()
    -> Result<(), Box<dyn std::error::Error>> {
        let db_name = "vb-isolation-v4.db";
        let (output, tmp_dir) = run_vb_internal(&["doctor", "--db", db_name])?;

        assert_vb_success(&output, |s| {
            s.contains("all checks passed") || s.contains("trim eligibility")
        });

        assert_db_created_at(&tmp_dir.path().join(db_name));
        assert_db_not_at(&std::env::current_dir()?.join(db_name));

        Ok(())
    }
    #[test]
    fn cli_doctor_with_db_runs() -> Result<(), Box<dyn std::error::Error>> {
        let output = run_vb(&["doctor", "--db", "nonexistent-db"])?;
        let stderr = String::from_utf8_lossy(&output.stderr);
        ensure!(
            !stderr.contains("missing argument"),
            "doctor with --db should not fail on arg parsing: {}",
            stderr
        )?;
        Ok(())
    }
    fn assert_vb_success(output: &Output, expect_stdout: fn(&str) -> bool) {
        assert!(
            output.status.success(),
            "exit code: {:?}\nstdout: {}\nstderr: {}",
            output.status.code(),
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        let stdout = String::from_utf8_lossy(&output.stdout);
        assert!(expect_stdout(&stdout), "unexpected output: {}", stdout);
    }

    fn assert_db_created_at(path: &std::path::Path) {
        assert!(path.exists(), "DB should exist at {:?}", path);
    }

    fn assert_db_not_at(path: &std::path::Path) {
        assert!(!path.exists(), "DB should not exist at {:?}", path);
    }
}

mod ipc_serve_command {
    use velvet_ballistics_workspace_tests::ensure;

    use super::*;

    #[test]
    fn cli_ipc_serve_without_socket_fails() -> Result<(), Box<dyn std::error::Error>> {
        let output = run_vb(&["ipc-serve", "--db", "journal-db"])?;
        ensure!(
            !output.status.success(),
            "ipc-serve without --socket should fail"
        )?;
        let stderr = String::from_utf8_lossy(&output.stderr);
        ensure!(
            stderr.contains("missing argument") || stderr.contains("--socket"),
            "should report missing --socket: {}",
            stderr
        )?;
        Ok(())
    }

    #[test]
    fn cli_ipc_serve_without_db_fails() -> Result<(), Box<dyn std::error::Error>> {
        let output = run_vb(&["ipc-serve", "--socket", "/tmp/socket"])?;
        ensure!(
            !output.status.success(),
            "ipc-serve without --db should fail"
        )?;
        Ok(())
    }
}

mod inspect_events_replay {
    use velvet_ballistics_workspace_tests::ensure;

    use super::*;

    #[test]
    fn cli_inspect_without_run_id_fails() -> Result<(), Box<dyn std::error::Error>> {
        let output = run_vb(&["inspect"])?;
        ensure!(
            !output.status.success(),
            "inspect without run_id should fail"
        )?;
        Ok(())
    }

    #[test]
    fn cli_inspect_without_db_fails() -> Result<(), Box<dyn std::error::Error>> {
        let output = run_vb(&["inspect", "42"])?;
        ensure!(!output.status.success(), "inspect without --db should fail")?;
        Ok(())
    }

    #[test]
    fn cli_events_without_run_id_fails() -> Result<(), Box<dyn std::error::Error>> {
        let output = run_vb(&["events"])?;
        ensure!(
            !output.status.success(),
            "events without run_id should fail"
        )?;
        Ok(())
    }

    #[test]
    fn cli_events_without_db_fails() -> Result<(), Box<dyn std::error::Error>> {
        let output = run_vb(&["events", "42"])?;
        ensure!(!output.status.success(), "events without --db should fail")?;
        Ok(())
    }

    #[test]
    fn cli_replay_without_run_id_fails() -> Result<(), Box<dyn std::error::Error>> {
        let output = run_vb(&["replay"])?;
        ensure!(
            !output.status.success(),
            "replay without run_id should fail"
        )?;
        Ok(())
    }

    #[test]
    fn cli_replay_without_db_fails() -> Result<(), Box<dyn std::error::Error>> {
        let output = run_vb(&["replay", "42"])?;
        ensure!(!output.status.success(), "replay without --db should fail")?;
        Ok(())
    }
}

mod submit_command {
    use velvet_ballistics_workspace_tests::ensure;

    use super::*;

    #[test]
    fn cli_submit_without_db_fails() -> Result<(), Box<dyn std::error::Error>> {
        let output = run_vb(&[
            "submit",
            "workflow.yaml",
            "--input-bin",
            "input.bin",
            "--durability",
            "journaled",
        ])?;
        ensure!(!output.status.success(), "submit without --db should fail")?;
        let stderr = String::from_utf8_lossy(&output.stderr);
        ensure!(
            stderr.contains("missing argument") || stderr.contains("--db"),
            "should report missing --db: {}",
            stderr
        )?;
        Ok(())
    }

    #[test]
    fn cli_submit_with_all_args_passes_parsing() -> Result<(), Box<dyn std::error::Error>> {
        let output = run_vb(&[
            "submit",
            "workflow.yaml",
            "--input-bin",
            "input.bin",
            "--durability",
            "journaled",
            "--db",
            "journal-db",
        ])?;
        let stderr = String::from_utf8_lossy(&output.stderr);
        ensure!(
            !stderr.contains("missing argument"),
            "should not fail on missing args: {}",
            stderr
        )?;
        Ok(())
    }
}

mod incident_command {
    use velvet_ballistics_workspace_tests::ensure;

    use super::*;

    #[test]
    fn cli_incident_without_run_id_fails() -> Result<(), Box<dyn std::error::Error>> {
        let output = run_vb(&["incident"])?;
        ensure!(
            !output.status.success(),
            "incident without run_id should fail"
        )?;
        Ok(())
    }

    #[test]
    fn cli_incident_without_db_fails() -> Result<(), Box<dyn std::error::Error>> {
        let output = run_vb(&["incident", "42"])?;
        ensure!(
            !output.status.success(),
            "incident without --db should fail"
        )?;
        Ok(())
    }
}

mod agent_context_command {
    use velvet_ballistics_workspace_tests::ensure;

    use super::*;

    #[test]
    fn cli_agent_context_without_args_succeeds() -> Result<(), Box<dyn std::error::Error>> {
        let output = run_vb(&["agent-context"])?;
        require_printed(&output, "\"active_gates\"")?;
        Ok(())
    }

    #[test]
    fn cli_agent_context_with_deliver_succeeds() -> Result<(), Box<dyn std::error::Error>> {
        let output = run_vb(&["agent-context", "--deliver", "file:test.jsonl"])?;
        let stderr = String::from_utf8_lossy(&output.stderr);
        ensure!(
            !stderr.contains("unknown flag"),
            "should not fail on --deliver flag: {}",
            stderr
        )?;
        Ok(())
    }
}

mod action_command {
    use velvet_ballistics_workspace_tests::ensure;

    use super::*;

    #[test]
    fn cli_action_list_succeeds() -> Result<(), Box<dyn std::error::Error>> {
        let output = run_vb(&["action", "list"])?;
        require_printed(&output, "id\tidempotency\tretry_safety")?;
        Ok(())
    }

    #[test]
    fn cli_action_inspect_without_id_fails() -> Result<(), Box<dyn std::error::Error>> {
        let output = run_vb(&["action", "inspect"])?;
        ensure!(
            !output.status.success(),
            "action inspect without id should fail"
        )?;
        Ok(())
    }

    #[test]
    fn cli_action_inspect_invalid_id_fails() -> Result<(), Box<dyn std::error::Error>> {
        let output = run_vb(&["action", "inspect", "not-a-number"])?;
        ensure!(
            !output.status.success(),
            "action inspect with invalid id should fail"
        )?;
        let stderr = String::from_utf8_lossy(&output.stderr);
        ensure!(
            stderr.contains("invalid action id") || stderr.contains("not-a-number"),
            "should report invalid action id: {}",
            stderr
        )?;
        Ok(())
    }

    #[test]
    fn cli_action_unknown_subcommand_fails() -> Result<(), Box<dyn std::error::Error>> {
        let output = run_vb(&["action", "unknown"])?;
        ensure!(
            !output.status.success(),
            "action with unknown subcommand should fail"
        )?;
        let stderr = String::from_utf8_lossy(&output.stderr);
        ensure!(
            stderr.contains("unknown action command") || stderr.contains("unknown"),
            "should report unknown action command: {}",
            stderr
        )?;
        Ok(())
    }
}

mod system_status_command {
    use velvet_ballistics_workspace_tests::ensure;

    use super::*;

    #[test]
    fn cli_system_without_subcommand_fails() -> Result<(), Box<dyn std::error::Error>> {
        let output = run_vb(&["system"])?;
        ensure!(
            !output.status.success(),
            "system without subcommand should fail"
        )?;
        let stderr = String::from_utf8_lossy(&output.stderr);
        ensure!(
            stderr.contains("system subcommand") || stderr.contains("missing"),
            "should report missing system subcommand: {}",
            stderr
        )?;
        Ok(())
    }

    #[test]
    fn cli_system_status_succeeds() -> Result<(), Box<dyn std::error::Error>> {
        let output = run_vb(&["system", "status"])?;
        require_printed(&output, "system_status:")?;
        Ok(())
    }

    #[test]
    fn cli_system_status_unknown_profile_fails() -> Result<(), Box<dyn std::error::Error>> {
        let output = run_vb(&["system", "status", "--profile", "deep"])?;
        ensure!(
            !output.status.success(),
            "system status with unknown profile should fail"
        )?;
        let stderr = String::from_utf8_lossy(&output.stderr);
        ensure!(
            stderr.contains("unknown profile") || stderr.contains("deep"),
            "should report unknown profile: {}",
            stderr
        )?;
        Ok(())
    }

    #[test]
    fn cli_system_status_unprobed_server_mode_fails() -> Result<(), Box<dyn std::error::Error>> {
        let output = run_vb(&["system", "status", "--server", "strict"])?;
        ensure!(
            !output.status.success(),
            "system status with strict server mode should fail"
        )?;
        let stderr = String::from_utf8_lossy(&output.stderr);
        ensure!(
            stderr.contains("server mode") || stderr.contains("strict"),
            "should report unprobed server mode: {}",
            stderr
        )?;
        Ok(())
    }
}

mod status_command {
    use velvet_ballistics_workspace_tests::ensure;

    use super::*;

    #[test]
    fn cli_status_without_args_succeeds() -> Result<(), Box<dyn std::error::Error>> {
        let output = run_vb(&["status"])?;
        require_printed(&output, "command_queue: depth=0")?;
        Ok(())
    }

    #[test]
    fn cli_status_queue_depth_out_of_range_fails() -> Result<(), Box<dyn std::error::Error>> {
        let output = run_vb(&["status", "--queue-depth", "1025"])?;
        ensure!(
            !output.status.success(),
            "status with queue-depth > 1024 should fail"
        )?;
        let stderr = String::from_utf8_lossy(&output.stderr);
        ensure!(
            stderr.contains("1024") || stderr.contains("queue-depth"),
            "should report out of range: {}",
            stderr
        )?;
        Ok(())
    }

    #[test]
    fn cli_status_active_runs_out_of_range_fails() -> Result<(), Box<dyn std::error::Error>> {
        let output = run_vb(&["status", "--active-runs", "1025"])?;
        ensure!(
            !output.status.success(),
            "status with active-runs > 1024 should fail"
        )?;
        Ok(())
    }

    #[test]
    fn cli_status_non_numeric_arg_fails() -> Result<(), Box<dyn std::error::Error>> {
        let output = run_vb(&["status", "--queue-depth", "many"])?;
        ensure!(
            !output.status.success(),
            "status with non-numeric value should fail"
        )?;
        Ok(())
    }
}

mod ai_context_command {
    use velvet_ballistics_workspace_tests::ensure;

    use super::*;

    #[test]
    fn cli_ai_context_without_run_id_fails() -> Result<(), Box<dyn std::error::Error>> {
        let output = run_vb(&["ai-context"])?;
        ensure!(
            !output.status.success(),
            "ai-context without run_id should fail"
        )?;
        Ok(())
    }

    #[test]
    fn cli_ai_context_without_db_fails() -> Result<(), Box<dyn std::error::Error>> {
        let output = run_vb(&["ai-context", "42"])?;
        ensure!(
            !output.status.success(),
            "ai-context without --db should fail"
        )?;
        Ok(())
    }

    #[test]
    fn cli_ai_context_with_all_args_passes_parsing() -> Result<(), Box<dyn std::error::Error>> {
        let output = run_vb(&["ai-context", "42", "--db", "journal-db"])?;
        let stderr = String::from_utf8_lossy(&output.stderr);
        ensure!(
            !stderr.contains("missing argument"),
            "should not fail on missing args: {}",
            stderr
        )?;
        Ok(())
    }
}

mod output_format {
    use velvet_ballistics_workspace_tests::ensure;

    use super::*;

    #[test]
    fn cli_validate_accepts_emit_yaml() -> Result<(), Box<dyn std::error::Error>> {
        let output = run_vb(&["validate", "--emit", "yaml", "workflow.yaml"])?;
        let stderr = String::from_utf8_lossy(&output.stderr);
        ensure!(
            !stderr.contains("unknown emit mode"),
            "should accept --emit yaml: {}",
            stderr
        )?;
        Ok(())
    }

    #[test]
    fn cli_run_accepts_json_flag() -> Result<(), Box<dyn std::error::Error>> {
        let output = run_vb(&[
            "run",
            "workflow.yaml",
            "--input-bin",
            "input.bin",
            "--durability",
            "none",
            "--json",
        ])?;
        let stderr = String::from_utf8_lossy(&output.stderr);
        ensure!(
            !stderr.contains("unknown flag"),
            "should accept --json: {}",
            stderr
        )?;
        Ok(())
    }
}

mod subcommand_help {
    use velvet_ballistics_workspace_tests::ensure;

    use super::*;

    #[test]
    fn cli_run_with_help_flag_shows_help() -> Result<(), Box<dyn std::error::Error>> {
        let output = run_vb(&["run", "--help"])?;
        ensure!(output.status.success(), "run --help should succeed")?;
        let stdout = String::from_utf8_lossy(&output.stdout);
        ensure!(
            stdout.contains("run") || stdout.contains("workflow"),
            "help output should mention run: {}",
            stdout
        )?;
        Ok(())
    }

    #[test]
    fn cli_validate_with_h_flag_shows_help() -> Result<(), Box<dyn std::error::Error>> {
        let output = run_vb(&["validate", "-h"])?;
        ensure!(output.status.success(), "validate -h should succeed")?;
        Ok(())
    }
}
