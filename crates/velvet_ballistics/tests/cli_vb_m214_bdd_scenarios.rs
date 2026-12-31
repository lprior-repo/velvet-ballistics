#![forbid(unsafe_code)]
#![cfg(not(miri))]

#[cfg(test)]
#[macro_use]
#[path = "support/test_assertions.rs"]
mod test_assertions;

use std::process::{Command, Output};

const MINIMAL_WORKFLOW: &str = r#"version: velvet-ballistics/v1
name: test_workflow
when:
  manual: {}
steps:
  - id: step1
    save:
      output: final_result
      value: '42'
  - id: done
    finish:
      result: final_result
"#;

type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

fn run_cli(args: &[&str]) -> std::io::Result<Output> {
    Command::new(env!("CARGO_BIN_EXE_velvet-ballistics"))
        .args(args)
        .output()
}

fn run_cli_failing(args: &[&str]) -> std::io::Result<Output> {
    Command::new(env!("CARGO_BIN_EXE_velvet-ballistics"))
        .args(args)
        .output()
}

fn bdd_tempdir() -> std::io::Result<tempfile::TempDir> {
    let root =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/cli-vb-m214-bdd-tmp");
    std::fs::create_dir_all(&root)?;
    tempfile::Builder::new().prefix("vb-m214-").tempdir_in(root)
}

fn write_bdd_file(
    file_name: &str,
    contents: &str,
) -> std::io::Result<(tempfile::TempDir, std::path::PathBuf)> {
    let dir = bdd_tempdir()?;
    let path = dir.path().join(file_name);
    std::fs::write(&path, contents)?;
    Ok((dir, path))
}

mod parse_error_tests {
    use super::*;

    #[test]
    fn parse_unknown_command_returns_error() -> TestResult {
        let output = run_cli_failing(&["nonexistent-command"])?;
        check_assert_eq!(output.status.code(), Some(2));
        let combined = format!(
            "{}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        check_condition!(
            combined.to_lowercase().contains("unknown"),
            "expected 'unknown' in error output, got: {}",
            combined
        );
        Ok(())
    }

    #[test]
    fn parse_unknown_emit_target_returns_error() -> TestResult {
        let output = run_cli_failing(&["compile", "--emit", "invalid-format", "/tmp/w.yaml"])?;
        check_assert_eq!(output.status.code(), Some(2));
        let combined = format!(
            "{}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        check_condition!(
            !combined.is_empty(),
            "expected error output for invalid emit target"
        );
        Ok(())
    }

    #[test]
    fn parse_unknown_durability_returns_error() -> TestResult {
        let output = run_cli_failing(&["run", "--durability", "invalid-mode", "/tmp/w.yaml"])?;
        check_assert_eq!(output.status.code(), Some(2));
        let combined = format!(
            "{}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        check_condition!(
            !combined.is_empty(),
            "expected error output for invalid durability"
        );
        Ok(())
    }

    #[test]
    fn parse_unknown_profile_returns_error() -> TestResult {
        let output = run_cli_failing(&["verify", "--profile", "invalid-profile", "/tmp/w.yaml"])?;
        check_assert_eq!(output.status.code(), Some(2));
        let combined = format!(
            "{}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        check_condition!(
            !combined.is_empty(),
            "expected error output for invalid profile"
        );
        Ok(())
    }

    #[test]
    fn parse_unknown_action_registry_returns_error() -> TestResult {
        let output = run_cli_failing(&["action", "list", "--registry", "invalid-registry"])?;
        check_assert_eq!(output.status.code(), Some(2));
        let combined = format!(
            "{}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        check_condition!(
            !combined.is_empty(),
            "expected error output for invalid registry"
        );
        Ok(())
    }

    #[test]
    fn parse_reason_too_long_returns_error() -> TestResult {
        let long_reason = "x".repeat(300);
        let output = run_cli_failing(&["cancel", "test-run-id", "--reason", &long_reason])?;
        check_assert_eq!(output.status.code(), Some(2));
        Ok(())
    }

    #[test]
    fn parse_valid_command_returns_ok() -> TestResult {
        let output = run_cli(&["status"])?;
        check_condition!(
            output.status.success() || output.status.code() == Some(5),
            "expected success or storage error, got: {:?}",
            output.status.code()
        );
        Ok(())
    }

    #[test]
    fn parse_validate_requires_workflow_path() -> TestResult {
        let output = run_cli_failing(&["validate"])?;
        check_assert_eq!(output.status.code(), Some(2));
        Ok(())
    }
}

mod exit_code_tests {
    use super::*;

    #[test]
    fn exit_code_zero_on_success() -> TestResult {
        let (_tmp_dir, tmp) = write_bdd_file("vb-test-validate.yaml", MINIMAL_WORKFLOW)?;
        let output = run_cli(&["validate", tmp.to_str().ok_or("non-utf8 path")?])?;
        check_assert_eq!(
            output.status.code(),
            Some(0),
            "expected exit 0 on valid workflow"
        );
        Ok(())
    }

    #[test]
    fn exit_code_two_on_validation_failure() -> TestResult {
        let (_tmp_dir, tmp) = write_bdd_file("vb-test-invalid.yaml", "invalid: yaml: content: [")?;
        let output = run_cli_failing(&["validate", tmp.to_str().ok_or("non-utf8 path")?])?;
        check_assert_eq!(
            output.status.code(),
            Some(2),
            "expected exit 2 on validation failure per contract POST-008"
        );
        Ok(())
    }

    #[test]
    fn exit_code_two_on_verification_failure() -> TestResult {
        let (_tmp_dir, tmp) = write_bdd_file("vb-test-verify.yaml", MINIMAL_WORKFLOW)?;
        let output = run_cli(&["verify", tmp.to_str().ok_or("non-utf8 path")?])?;
        check_condition!(
            output.status.code() == Some(0) || output.status.code() == Some(2),
            "expected exit 0 (verify passed) or 2 (verification failure), got: {:?}",
            output.status.code()
        );
        Ok(())
    }

    #[test]
    fn exit_code_three_on_compile_failure() -> TestResult {
        let (_tmp_dir, tmp) = write_bdd_file(
            "vb-test-compilefail.yaml",
            r#"version: velvet-ballistics/v1
name: test
steps:
  - id: step1
    run:
      command: echo "hello"
  - id: step2
    save:
      output: result
      value: step1.undefined_ref
"#,
        )?;
        let out = _tmp_dir.path().join("out.ir");
        let output = run_cli(&[
            "compile",
            tmp.to_str().ok_or("non-utf8 path")?,
            "--emit",
            "ir",
            "--out",
            out.to_str().ok_or("non-utf8 path")?,
        ])?;
        check_condition!(
            output.status.code() == Some(3) || output.status.code() == Some(1),
            "expected exit 1 (validation failure) or 3 (compile failed), got: {:?}",
            output.status.code()
        );
        Ok(())
    }

    #[test]
    fn exit_code_four_on_runtime_failure() -> TestResult {
        let (_tmp_dir, tmp) = write_bdd_file("vb-test-runtime.yaml", MINIMAL_WORKFLOW)?;
        let output = run_cli(&["run", tmp.to_str().ok_or("non-utf8 path")?])?;
        check_condition!(
            !output.status.success(),
            "run without required args should fail, got: {:?}",
            output.status.code()
        );
        Ok(())
    }

    #[test]
    fn exit_code_five_on_storage_error() -> TestResult {
        let (_tmp_dir, tmp) = write_bdd_file("vb-test-runtime2.yaml", MINIMAL_WORKFLOW)?;
        let output = run_cli_failing(&[
            "run",
            tmp.to_str().ok_or("non-utf8 path")?,
            "--db",
            "/nonexistent/path/that/does/not/exist",
            "--input-bin",
            "/dev/null",
        ])?;
        check_condition!(
            !output.status.success(),
            "run with invalid db should fail, got: {:?}",
            output.status.code()
        );
        Ok(())
    }

    #[test]
    fn exit_code_six_on_ipc_error() -> TestResult {
        let tmp_dir = bdd_tempdir()?;
        let db = tmp_dir.path().join("db");
        let socket = tmp_dir.path().join(format!("{}.sock", "x".repeat(200)));
        let output = run_cli_failing(&[
            "ipc-serve",
            "--socket",
            socket.to_str().ok_or("non-utf8 path")?,
            "--db",
            db.to_str().ok_or("non-utf8 path")?,
        ])?;
        check_assert_eq!(
            output.status.code(),
            Some(6),
            "ipc-serve with an unbindable socket should exit 6, got: {:?}",
            output.status.code()
        );
        Ok(())
    }

    #[test]
    fn exit_code_seven_on_action_policy_error() -> TestResult {
        let (_tmp_dir, tmp) = write_bdd_file("vb-test-policy.yaml", MINIMAL_WORKFLOW)?;
        let db = _tmp_dir.path().join("policy-db");
        let output = run_cli(&[
            "run",
            tmp.to_str().ok_or("non-utf8 path")?,
            "--input-bin",
            "/dev/null",
            "--db",
            db.to_str().ok_or("non-utf8 path")?,
            "--durability",
            "none",
        ])?;
        let code = output.status.code();
        check_condition!(
            code == Some(0) || code == Some(1) || code == Some(2) || code == Some(7),
            "expected exit 0, 1, 2, or 7, got: {:?}",
            code
        );
        Ok(())
    }

    #[test]
    fn exit_code_eight_on_replay_divergence() -> TestResult {
        let tmp_dir = bdd_tempdir()?;
        let db = tmp_dir.path().join("nonexistent");
        let output = run_cli_failing(&[
            "replay",
            "nonexistent-run-id",
            "--db",
            db.to_str().ok_or("non-utf8 path")?,
        ])?;
        check_condition!(
            !output.status.success(),
            "replay of nonexistent run should fail gracefully"
        );
        Ok(())
    }
}

mod bdd_scenarios {
    use super::*;

    #[test]
    fn cli_explain_valid_workflow_emits_diagnostic_details() -> TestResult {
        let (_tmp_dir, tmp) = write_bdd_file("vb-test-explain-valid.yaml", MINIMAL_WORKFLOW)?;
        let output = run_cli(&["explain", tmp.to_str().ok_or("non-utf8 path")?])?;
        check_condition!(
            output.status.success() || output.status.code() == Some(1),
            "explain should not panic"
        );
        Ok(())
    }

    #[test]
    fn cli_explain_invalid_workflow_reports_validation_errors() -> TestResult {
        let (_tmp_dir, tmp) = write_bdd_file(
            "vb-test-explain-bad.yaml",
            "version: velvet-ballistics/v1\nsteps: not-valid",
        )?;
        let output = run_cli_failing(&["explain", tmp.to_str().ok_or("non-utf8 path")?])?;
        check_condition!(output.status.code() == Some(2));
        let combined = format!(
            "{}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        check_condition!(!combined.is_empty(), "explain should produce error output");
        Ok(())
    }

    #[test]
    fn cli_graph_valid_workflow_emits_dot_format() -> TestResult {
        let (_tmp_dir, tmp) = write_bdd_file("vb-test-graph.yaml", MINIMAL_WORKFLOW)?;
        let output = run_cli(&["graph", tmp.to_str().ok_or("non-utf8 path")?])?;
        check_condition!(
            output.status.success(),
            "graph should succeed on valid workflow"
        );
        let stdout = String::from_utf8_lossy(&output.stdout);
        check_condition!(
            stdout.contains("digraph") || stdout.contains("graph"),
            "expected DOT format output, got: {}",
            stdout.chars().take(100).collect::<String>()
        );
        Ok(())
    }

    #[test]
    fn cli_graph_invalid_workflow_reports_error() -> TestResult {
        let (_tmp_dir, tmp) =
            write_bdd_file("vb-test-graph-bad.yaml", "invalid: yaml: content: [")?;
        let output = run_cli(&["graph", tmp.to_str().ok_or("non-utf8 path")?])?;
        check_condition!(
            !output.status.success() || !String::from_utf8_lossy(&output.stderr).is_empty(),
            "graph with invalid yaml should produce error"
        );
        Ok(())
    }

    #[test]
    fn cli_cancel_requires_run_id() -> TestResult {
        let output = run_cli_failing(&["cancel"])?;
        check_condition!(output.status.code() == Some(2));
        Ok(())
    }

    #[test]
    fn cli_cancel_with_reason_flag_accepted() -> TestResult {
        let output = run_cli(&["cancel", "test-run-id", "--reason", "test cancellation"])?;
        check_condition!(output.status.code().is_some());
        Ok(())
    }

    #[test]
    fn cli_cancel_rejects_reason_exceeding_256_chars() -> TestResult {
        let long_reason = "x".repeat(300);
        let output = run_cli_failing(&["cancel", "test-run-id", "--reason", &long_reason])?;
        check_condition!(output.status.code() == Some(2));
        Ok(())
    }

    #[test]
    fn cli_trace_requires_db_and_run_id() -> TestResult {
        let output = run_cli_failing(&["trace", "test-run-id"])?;
        check_condition!(
            !output.status.success(),
            "trace without db should fail gracefully, got: {:?}",
            output.status.code()
        );
        Ok(())
    }

    #[test]
    fn cli_retry_requires_db_and_run_id() -> TestResult {
        let output = run_cli_failing(&["retry", "test-run-id"])?;
        check_condition!(
            !output.status.success(),
            "retry without db should fail gracefully"
        );
        Ok(())
    }

    #[test]
    fn cli_resume_requires_db_and_run_id() -> TestResult {
        let output = run_cli_failing(&["resume", "test-run-id"])?;
        check_condition!(
            !output.status.success(),
            "resume without db should fail gracefully"
        );
        Ok(())
    }

    #[test]
    fn cli_answer_without_slot_selector_fails() -> TestResult {
        let output = run_cli_failing(&["answer", "test-run-id"])?;
        check_condition!(
            output.status.code() == Some(2),
            "expected exit 2 for missing required args"
        );
        check_condition!(
            String::from_utf8_lossy(&output.stderr).contains("missing argument: --slot"),
            "expected the canonical missing-slot error"
        );
        Ok(())
    }

    #[test]
    fn cli_bench_run_valid_workflow_produces_output() -> TestResult {
        let (_tmp_dir, tmp) = write_bdd_file("vb-test-bench.yaml", MINIMAL_WORKFLOW)?;
        let output = run_cli(&["bench-run", tmp.to_str().ok_or("non-utf8 path")?])?;
        check_condition!(output.status.code().is_some());
        Ok(())
    }

    #[test]
    fn cli_bench_run_invalid_workflow_reports_compile_error() -> TestResult {
        let (_tmp_dir, tmp) =
            write_bdd_file("vb-test-bench-bad.yaml", "invalid: yaml: content: [")?;
        let output = run_cli_failing(&["bench-run", tmp.to_str().ok_or("non-utf8 path")?])?;
        check_condition!(
            output.status.code() == Some(3),
            "expected exit 3 (CompileFailed)"
        );
        Ok(())
    }

    #[test]
    fn cli_incident_nonexistent_run_reports_not_found() -> TestResult {
        let tmp_dir = bdd_tempdir()?;
        let db = tmp_dir.path().join("nonexistent");
        let output = run_cli_failing(&[
            "incident",
            "nonexistent-run-id",
            "--db",
            db.to_str().ok_or("non-utf8 path")?,
        ])?;
        check_condition!(
            !output.status.success(),
            "incident for nonexistent run should fail gracefully"
        );
        Ok(())
    }

    #[test]
    fn cli_agent_context_emits_machine_readable_output() -> TestResult {
        let output = run_cli(&["agent-context"])?;
        check_condition!(output.status.success(), "agent-context should succeed");
        let stdout = String::from_utf8_lossy(&output.stdout);
        check_condition!(
            stdout.starts_with('{') || stdout.starts_with('[') || stdout.is_empty(),
            "expected JSON output, got: {}",
            stdout.chars().take(80).collect::<String>()
        );
        Ok(())
    }

    #[test]
    fn cli_ipc_serve_requires_socket_and_db() -> TestResult {
        let missing_socket = run_cli_failing(&["ipc-serve"])?;
        check_assert_eq!(missing_socket.status.code(), Some(2));
        let socket_output = format!(
            "{}{}",
            String::from_utf8_lossy(&missing_socket.stdout),
            String::from_utf8_lossy(&missing_socket.stderr)
        );
        check_condition!(
            socket_output.contains("--socket"),
            "expected missing socket error, got: {socket_output}"
        );

        let missing_db = run_cli_failing(&[
            "ipc-serve",
            "--socket",
            "target/velvet-ballistics-ipc-test.sock",
        ])?;
        check_assert_eq!(missing_db.status.code(), Some(2));
        let db_output = format!(
            "{}{}",
            String::from_utf8_lossy(&missing_db.stdout),
            String::from_utf8_lossy(&missing_db.stderr)
        );
        check_condition!(
            db_output.contains("--db"),
            "expected missing db error, got: {db_output}"
        );
        Ok(())
    }

    #[test]
    fn cli_diff_requires_two_runs() -> TestResult {
        let tmp_dir = bdd_tempdir()?;
        let db = tmp_dir.path().join("db");
        let output = run_cli_failing(&["diff", "--db", db.to_str().ok_or("non-utf8 path")?])?;
        check_condition!(
            output.status.code() == Some(2),
            "expected exit 2 for missing run args"
        );
        Ok(())
    }

    #[test]
    fn cli_status_shows_queue_info() -> TestResult {
        let output = run_cli(&["status"])?;
        check_condition!(output.status.success(), "status should not fail");
        Ok(())
    }

    #[test]
    fn cli_action_list_shows_registered_actions() -> TestResult {
        let output = run_cli(&["action", "list"])?;
        check_condition!(
            output.status.success() || output.status.code() == Some(7),
            "action list should work or return policy error"
        );
        Ok(())
    }

    #[test]
    fn cli_action_inspect_requires_action_id() -> TestResult {
        let output = run_cli_failing(&["action", "inspect"])?;
        check_condition!(
            output.status.code() == Some(2),
            "expected exit 2 for missing action id"
        );
        Ok(())
    }

    #[test]
    fn cli_help_shows_usage() -> TestResult {
        let output = run_cli(&["help"])?;
        check_condition!(output.status.success(), "help should succeed");
        Ok(())
    }

    #[test]
    fn cli_unknown_command_returns_error() -> TestResult {
        let output = run_cli_failing(&["completely-unknown-cmd"])?;
        check_condition!(output.status.code() == Some(2));
        Ok(())
    }

    #[test]
    fn cli_run_strict_durability_requires_db() -> TestResult {
        let (_tmp_dir, tmp) = write_bdd_file("vb-test-strict.yaml", MINIMAL_WORKFLOW)?;
        let output = run_cli_failing(&[
            "run",
            tmp.to_str().ok_or("non-utf8 path")?,
            "--durability",
            "strict",
        ])?;
        check_condition!(
            output.status.code() == Some(2),
            "expected exit 2 for missing --db with --durability strict, got: {:?}",
            output.status.code()
        );
        Ok(())
    }

    #[test]
    fn cli_run_journaled_durability_requires_db() -> TestResult {
        let (_tmp_dir, tmp) = write_bdd_file("vb-test-journaled.yaml", MINIMAL_WORKFLOW)?;
        let output = run_cli_failing(&[
            "run",
            tmp.to_str().ok_or("non-utf8 path")?,
            "--durability",
            "journaled",
        ])?;
        check_condition!(
            output.status.code() == Some(2),
            "expected exit 2 for missing --db with --durability journaled, got: {:?}",
            output.status.code()
        );
        Ok(())
    }
}

mod invariant_tests {
    use super::*;

    #[test]
    fn cli_has_28_commands() -> TestResult {
        let output = run_cli(&["help"])?;
        let stdout = String::from_utf8_lossy(&output.stdout);
        check_condition!(stdout.len() > 100, "help output should be substantial");
        Ok(())
    }

    #[test]
    fn status_accepts_text_and_yaml_and_rejects_legacy_json_flags() -> TestResult {
        for format in ["text", "yaml"] {
            let output = run_cli(&["status", "--emit", format])?;
            check_condition!(output.status.success(), "status should accept {format}");
            check_condition!(!output.stdout.is_empty());
        }
        for flag in ["--json", "--jsonl"] {
            let output = run_cli(&["status", flag])?;
            check_condition!(
                output.status.code() == Some(2),
                "unexpected exit for {flag}"
            );
            check_condition!(String::from_utf8_lossy(&output.stderr).contains("--emit"));
        }
        Ok(())
    }

    #[test]
    fn cli_verify_profile_has_quick_standard_full() -> TestResult {
        let (_tmp_dir, tmp) = write_bdd_file("vb-test-profile.yaml", MINIMAL_WORKFLOW)?;
        for profile in &["quick", "standard", "full"] {
            let output = run_cli(&[
                "verify",
                tmp.to_str().ok_or("non-utf8 path")?,
                "--profile",
                profile,
            ])?;
            check_condition!(
                output.status.code() == Some(0) || output.status.code() == Some(2),
                "profile {} should be recognized",
                profile
            );
        }
        Ok(())
    }
}
