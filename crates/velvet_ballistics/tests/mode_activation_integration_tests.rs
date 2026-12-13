#![forbid(unsafe_code)]

use std::ffi::{OsStr, OsString};
use std::fs;
use std::path::PathBuf;
use std::process::{Command, Output};

const VALID_WORKFLOW: &str = r#"
version: velvet-ballistics/v1
name: test
when:
  manual: {}
steps:
  - id: first
    set:
      output: saved
      value: "1"
  - id: done
    finish:
      result: saved
"#;

const INVALID_WORKFLOW: &str = r#"
version: velvet-ballistics/v1
name: test
when:
  manual: {}
steps:
  - id: step1
"#;

fn velvet_bin() -> PathBuf {
    if let Some(path) = option_env!("CARGO_BIN_EXE_velvet-ballistics") {
        return PathBuf::from(path);
    }

    if let Some(path) = std::env::var_os("CARGO_BIN_EXE_velvet-ballistics") {
        return PathBuf::from(path);
    }

    match std::env::current_exe() {
        Ok(test_exe) => match test_exe.ancestors().find(|path| {
            path.file_name()
                .map(|name| name == "debug" || name == "release")
                .unwrap_or(false)
        }) {
            Some(profile_dir) => profile_dir.join("velvet-ballistics"),
            None => PathBuf::from("target")
                .join("debug")
                .join("velvet-ballistics"),
        },
        Err(_) => PathBuf::from("target")
            .join("debug")
            .join("velvet-ballistics"),
    }
}

fn run_bin<I>(args: I) -> Output
where
    I: IntoIterator,
    I::Item: AsRef<OsStr>,
{
    let mut command = Command::new(velvet_bin());
    let mut is_first = true;

    for arg in args {
        let arg = arg.as_ref();
        if is_first && arg == OsStr::new("velvet-ballistics") {
            is_first = false;
            continue;
        }
        is_first = false;
        command.arg(arg);
    }

    let output = command.output();
    assert!(
        output.is_ok(),
        "velvet-ballistics binary must be built: {output:?}"
    );
    match output {
        Ok(output) => output,
        Err(_) => std::process::abort(),
    }
}

fn temp_workflow(contents: &str) -> tempfile::TempDir {
    let dir = must_tempdir("tempdir available");
    let workflow_path = dir.path().join("workflow.yaml");
    must_write(&workflow_path, contents.as_bytes(), "workflow writable");
    dir
}

fn temp_input_bin() -> tempfile::TempDir {
    let dir = must_tempdir("tempdir available");
    let input_path = dir.path().join("input.bin");
    must_write(&input_path, b"", "input bin writable");
    dir
}

fn must_tempdir(message: &str) -> tempfile::TempDir {
    let root =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/mode-activation-tmp");
    let root_ready = fs::create_dir_all(&root);
    assert!(root_ready.is_ok(), "{message}: {root_ready:?}");
    let dir = tempfile::Builder::new()
        .prefix("vb-mode-activation-")
        .tempdir_in(root);
    assert!(dir.is_ok(), "{message}: {dir:?}");
    match dir {
        Ok(dir) => dir,
        Err(_) => std::process::abort(),
    }
}

fn must_write(path: &std::path::Path, bytes: &[u8], message: &str) {
    let written = fs::write(path, bytes);
    assert!(written.is_ok(), "{message}: {written:?}");
}

fn must_metadata(path: &std::path::Path) -> std::fs::Metadata {
    let metadata = fs::metadata(path);
    assert!(metadata.is_ok(), "output metadata: {metadata:?}");
    match metadata {
        Ok(metadata) => metadata,
        Err(_) => std::process::abort(),
    }
}

#[test]
fn validate_succeeds_on_valid_workflow_without_storage() {
    let dir = temp_workflow(VALID_WORKFLOW);
    let workflow = dir.path().join("workflow.yaml");

    let output = run_bin(["velvet-ballistics", "validate", &workflow.to_string_lossy()]);

    assert_eq!(
        output.status.code(),
        Some(0),
        "validate must exit 0 on valid workflow, stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn validate_fails_on_invalid_workflow_without_storage() {
    let dir = temp_workflow(INVALID_WORKFLOW);
    let workflow = dir.path().join("workflow.yaml");

    let output = run_bin(["velvet-ballistics", "validate", &workflow.to_string_lossy()]);

    assert_eq!(
        output.status.code(),
        Some(2),
        "validate on invalid workflow must exit 2 (ValidationFailed), stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn validate_succeeds_when_no_storage_path_exists() {
    let dir = temp_workflow(VALID_WORKFLOW);
    let workflow = dir.path().join("workflow.yaml");

    let output = run_bin(["velvet-ballistics", "validate", &workflow.to_string_lossy()]);

    assert_eq!(
        output.status.code(),
        Some(0),
        "validate must succeed (exit 0) even without storage, stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn verify_succeeds_on_passing_workflow() {
    let dir = temp_workflow(VALID_WORKFLOW);
    let workflow = dir.path().join("workflow.yaml");

    let output = run_bin([
        "velvet-ballistics",
        "verify",
        &workflow.to_string_lossy(),
        "--profile",
        "quick",
    ]);

    assert_eq!(
        output.status.code(),
        Some(0),
        "verify must exit 0 on passing workflow, stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        stdout.trim().ends_with("verified"),
        "verify output must end with 'verified', got: {}",
        stdout
    );
}

#[test]
fn verify_succeeds_with_json_output() {
    let dir = temp_workflow(VALID_WORKFLOW);
    let workflow = dir.path().join("workflow.yaml");

    let output = run_bin([
        "velvet-ballistics",
        "verify",
        &workflow.to_string_lossy(),
        "--profile",
        "quick",
        "--emit",
        "yaml",
    ]);

    assert_eq!(output.status.code(), Some(0));
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        stdout.contains("success: true"),
        "YAML must have success: true: {stdout}"
    );
    assert!(
        stdout.contains("profile: quick"),
        "YAML must have profile: quick: {stdout}"
    );
}

#[test]
fn verify_fails_with_exit_2_on_failing_workflow() {
    let dir = temp_workflow(INVALID_WORKFLOW);
    let workflow = dir.path().join("workflow.yaml");

    let output = run_bin(["velvet-ballistics", "verify", &workflow.to_string_lossy()]);

    assert_eq!(
        output.status.code(),
        Some(2),
        "verify on structurally invalid workflow must exit 2 (ValidationFailed)"
    );
}

#[test]
fn verify_does_not_require_db() {
    let dir = temp_workflow(VALID_WORKFLOW);
    let workflow = dir.path().join("workflow.yaml");

    let output = run_bin(["velvet-ballistics", "verify", &workflow.to_string_lossy()]);

    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        !stderr.contains("missing argument: --db"),
        "verify must NOT require --db, stderr: {stderr}"
    );
}

#[test]
fn compile_produces_ir_without_storage() {
    let dir = temp_workflow(VALID_WORKFLOW);
    let workflow = dir.path().join("workflow.yaml");
    let output_path = dir.path().join("out.vbir");

    let output = run_bin([
        "velvet-ballistics",
        "compile",
        &workflow.to_string_lossy(),
        "--emit",
        "ir",
        "--out",
        &output_path.to_string_lossy(),
    ]);

    assert_eq!(
        output.status.code(),
        Some(0),
        "compile must exit 0, stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(output_path.exists(), "compile must produce output file");
    let meta = must_metadata(&output_path);
    assert!(meta.len() > 0, "compile output must be non-empty");
}

#[test]
fn bench_run_executes_in_memory_without_storage() {
    let dir = temp_workflow(VALID_WORKFLOW);
    let workflow = dir.path().join("workflow.yaml");

    let output = run_bin([
        "velvet-ballistics",
        "bench-run",
        &workflow.to_string_lossy(),
    ]);

    assert_eq!(
        output.status.code(),
        Some(0),
        "bench-run must exit 0 on valid workflow, stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        stdout.contains("compile:"),
        "output must have compile: timing"
    );
    assert!(
        stdout.contains("execute:"),
        "output must have execute: timing"
    );
}

#[test]
fn bench_run_does_not_fail_with_storage_error() {
    let dir = temp_workflow(VALID_WORKFLOW);
    let workflow = dir.path().join("workflow.yaml");
    let missing_db = dir.path().join("nonexistent_journal_path");

    let output = run_bin([
        "velvet-ballistics",
        "bench-run",
        &workflow.to_string_lossy(),
        "--db",
        &missing_db.to_string_lossy(),
    ]);

    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        !stderr.contains("StorageError") || output.status.code() == Some(0),
        "bench-run must NOT fail with StorageError (5), stderr: {stderr}"
    );
}

#[test]
fn agent_context_emits_cli_schema_without_storage() {
    let output = run_bin(["velvet-ballistics", "agent-context"]);

    assert_eq!(
        output.status.code(),
        Some(0),
        "agent-context must exit 0, stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        stdout.contains("schema_version"),
        "output must have schema_version"
    );
    assert!(
        stdout.contains("AgentContext"),
        "output must have AgentContext"
    );
}

#[test]
fn status_reports_in_memory_without_storage() {
    let output = run_bin(["velvet-ballistics", "status"]);

    assert_eq!(
        output.status.code(),
        Some(0),
        "status must exit 0, stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        stdout.contains("running:") || stdout.contains("shutting_down:"),
        "status output must have running/shutting_down, got: {stdout}"
    );
}

#[test]
fn graph_outputs_dot_without_storage() {
    let dir = temp_workflow(VALID_WORKFLOW);
    let workflow = dir.path().join("workflow.yaml");

    let output = run_bin(["velvet-ballistics", "graph", &workflow.to_string_lossy()]);

    assert_eq!(
        output.status.code(),
        Some(0),
        "graph must exit 0, stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        stdout.contains("digraph") || stdout.contains("graph"),
        "graph output must contain DOT digraph, got: {stdout}"
    );
}

#[test]
fn simulate_dry_runs_without_storage() {
    let dir = temp_workflow(VALID_WORKFLOW);
    let workflow = dir.path().join("workflow.yaml");

    let output = run_bin(["velvet-ballistics", "simulate", &workflow.to_string_lossy()]);

    assert_eq!(
        output.status.code(),
        Some(0),
        "simulate must exit 0, stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn action_list_succeeds_without_storage() {
    let output = run_bin(["velvet-ballistics", "action", "list"]);

    assert_eq!(
        output.status.code(),
        Some(0),
        "action list must exit 0, stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn action_inspect_succeeds_without_storage() {
    let output = run_bin(["velvet-ballistics", "action", "inspect", "1"]);

    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        !stderr.contains("StorageError"),
        "action inspect must NOT fail with StorageError (5), stderr: {stderr}"
    );
}

#[test]
fn run_durability_none_skips_storage() {
    let dir = temp_workflow(VALID_WORKFLOW);
    let workflow = dir.path().join("workflow.yaml");
    let input_dir = temp_input_bin();
    let input = input_dir.path().join("input.bin");

    let output = run_bin([
        "velvet-ballistics",
        "run",
        &workflow.to_string_lossy(),
        "--input-bin",
        &input.to_string_lossy(),
        "--durability",
        "none",
    ]);

    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        !stderr.contains("error opening journal"),
        "run durability=none must NOT attempt journal open, stderr: {stderr}"
    );
    assert!(
        !stderr.contains("StorageError"),
        "run durability=none must NOT produce StorageError, stderr: {stderr}"
    );
}

#[test]
fn inspect_fails_fast_with_storage_error_on_invalid_path() {
    let dir = must_tempdir("invalid db tempdir");
    let invalid_db = dir.path().join("not-a-directory");
    must_write(
        &invalid_db,
        b"not a fjall directory",
        "invalid db sentinel writable",
    );

    let output = run_bin([
        "velvet-ballistics",
        "inspect",
        "1",
        "--db",
        &invalid_db.to_string_lossy(),
    ]);

    assert_eq!(
        output.status.code(),
        Some(5),
        "inspect on invalid path must exit 5 (StorageError), stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("journal") || stderr.contains("error opening"),
        "error must mention journal/path, stderr: {stderr}"
    );
}

#[test]
fn doctor_fails_fast_on_invalid_path() {
    let dir = must_tempdir("invalid db tempdir");
    let invalid_db = dir.path().join("not-a-directory");
    must_write(
        &invalid_db,
        b"not a fjall directory",
        "invalid db sentinel writable",
    );

    let output = run_bin([
        "velvet-ballistics",
        "doctor",
        "--db",
        &invalid_db.to_string_lossy(),
    ]);

    assert_eq!(
        output.status.code(),
        Some(5),
        "doctor on invalid path must exit 5 (StorageError), stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn submit_opens_fjall_journal() {
    let dir = temp_workflow(VALID_WORKFLOW);
    let workflow = dir.path().join("workflow.yaml");
    let input_dir = temp_input_bin();
    let input = input_dir.path().join("input.bin");
    let journal_dir = must_tempdir("journal dir");
    let journal = journal_dir.path().join("fjall-db");

    let output = run_bin([
        "velvet-ballistics",
        "submit",
        &workflow.to_string_lossy(),
        "--input-bin",
        &input.to_string_lossy(),
        "--db",
        &journal.to_string_lossy(),
        "--durability",
        "journaled",
    ]);

    assert_eq!(
        output.status.code(),
        Some(0),
        "submit must exit 0 when journal opens, stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn unknown_command_exits_with_code_2_and_lists_valid_commands() {
    let output = run_bin(["velvet-ballistics", "foobar"]);

    assert_eq!(
        output.status.code(),
        Some(2),
        "unknown command must exit 2 (ValidationFailed)"
    );
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("foobar") || stderr.contains("unknown command"),
        "error must mention unknown command, stderr: {stderr}"
    );
    assert!(
        stderr.contains("expected one of") || stderr.contains("valid commands"),
        "error must enumerate valid commands, stderr: {stderr}"
    );
}

#[test]
fn inspect_without_db_fails() {
    let dir = temp_workflow(VALID_WORKFLOW);
    let _workflow = dir.path().join("workflow.yaml");

    let output = run_bin(["velvet-ballistics", "inspect", "1"]);

    assert_ne!(
        output.status.code(),
        Some(0),
        "inspect without --db must fail"
    );
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("--db") || stderr.contains("missing"),
        "error must mention missing --db, stderr: {stderr}"
    );
}

#[test]
fn pure_commands_exit_independent_of_storage_availability() {
    let dir = temp_workflow(VALID_WORKFLOW);
    let workflow = dir.path().join("workflow.yaml");

    let output = run_bin(["velvet-ballistics", "validate", &workflow.to_string_lossy()]);

    assert_eq!(
        output.status.code(),
        Some(0),
        "validate must exit 0 for valid workflow regardless of storage existence"
    );
}

#[test]
fn all_pure_commands_do_not_produce_storage_error() {
    let dir = temp_workflow(VALID_WORKFLOW);
    let workflow = dir.path().join("workflow.yaml");
    let out_path = dir.path().join("out.vbir");

    let workflow_path = workflow.to_string_lossy().into_owned();
    let out_path = out_path.to_string_lossy().into_owned();
    let pure_commands: Vec<(&str, Vec<&str>)> = vec![
        ("validate", vec!["validate", &workflow_path]),
        (
            "verify",
            vec!["verify", &workflow_path, "--profile", "quick"],
        ),
        ("explain", vec!["explain", &workflow_path]),
        (
            "compile",
            vec![
                "compile",
                &workflow_path,
                "--emit",
                "ir",
                "--out",
                &out_path,
            ],
        ),
        ("graph", vec!["graph", &workflow_path]),
        ("simulate", vec!["simulate", &workflow_path]),
        ("bench-run", vec!["bench-run", &workflow_path]),
        ("agent-context", vec!["agent-context"]),
        ("status", vec!["status"]),
    ];

    for (name, mut args) in pure_commands {
        args.insert(0, "velvet-ballistics");
        let output = run_bin(args.into_iter().map(OsString::from).collect::<Vec<_>>());

        assert_ne!(
            output.status.code(),
            Some(5),
            "Pure command '{name}' must NOT exit with StorageError (5), stderr: {}",
            String::from_utf8_lossy(&output.stderr)
        );
    }
}
