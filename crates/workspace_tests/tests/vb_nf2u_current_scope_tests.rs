#![forbid(unsafe_code)]

use velvet_ballistics_workspace_tests::ensure;

use std::error::Error;
use std::process::Command;

const WORKSPACE_ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");

fn run_cli(args: &[&str]) -> Result<CommandOutput, Box<dyn Error>> {
    let mut command = match std::env::var_os("CARGO_BIN_EXE_velvet-ballistics") {
        Some(binary) => Command::new(binary),
        None => {
            let mut command = Command::new("cargo");
            command.args([
                "run",
                "--quiet",
                "--manifest-path",
                concat!(env!("CARGO_MANIFEST_DIR"), "/../../Cargo.toml"),
                "-p",
                "velvet-ballistics",
                "--",
            ]);
            command
        }
    };
    let output = command
        .current_dir(WORKSPACE_ROOT)
        .args(args)
        .output()
        .map_err(|e| format!("failed to run CLI: {e}"))?;

    let stdout = String::from_utf8_lossy(&output.stdout).into_owned();
    let stderr = String::from_utf8_lossy(&output.stderr).into_owned();

    Ok(CommandOutput {
        status: output.status.code(),
        stdout,
        stderr,
    })
}

struct CommandOutput {
    status: Option<i32>,
    stdout: String,
    stderr: String,
}

impl CommandOutput {
    fn success(&self) -> bool {
        self.status == Some(0)
    }

    fn all_output(&self) -> String {
        format!("{}\n{}", self.stdout, self.stderr)
    }
}

#[test]
fn removed_ui_command_is_refused_with_unknown_command_error() -> Result<(), Box<dyn Error>> {
    let output = run_cli(&["ui"])?;
    ensure!(!output.success(), "ui command should fail")?;
    let all = output.all_output();
    ensure!(
        all.contains("unknown command: ui"),
        "expected 'unknown command: ui' in output, got: {all}"
    )?;
    Ok(())
}

#[test]
fn removed_ui_release_command_is_not_registered() -> Result<(), Box<dyn Error>> {
    let output = run_cli(&["ui-release"])?;
    ensure!(!output.success(), "ui-release command should fail")?;
    let all = output.all_output();
    ensure!(
        all.contains("unknown command: ui-release"),
        "expected 'unknown command: ui-release' in output, got: {all}"
    )?;
    Ok(())
}

#[test]
fn cli_help_lists_current_command_surface() -> Result<(), Box<dyn Error>> {
    let output = run_cli(&["help"])?;
    ensure!(output.success(), "help command should succeed")?;
    let stdout = &output.stdout;

    ensure!(stdout.contains("validate"), "missing validate command")?;
    ensure!(stdout.contains("verify"), "missing verify command")?;
    ensure!(stdout.contains("compile"), "missing compile command")?;
    ensure!(stdout.contains("run"), "missing run command")?;
    ensure!(stdout.contains("replay"), "missing replay command")?;
    ensure!(stdout.contains("inspect"), "missing inspect command")?;
    ensure!(stdout.contains("doctor"), "missing doctor command")?;

    ensure!(!stdout.contains("  ui "), "ui command should not be listed")?;
    ensure!(
        !stdout.contains("  ui-release "),
        "ui-release command should not be listed"
    )?;
    Ok(())
}

#[test]
fn cli_version_prints_version_string() -> Result<(), Box<dyn Error>> {
    let output = run_cli(&["version"])?;
    ensure!(output.success(), "version command should succeed")?;
    ensure!(
        output.stdout.contains("velvet-ballistics"),
        "version output should contain product name"
    )?;
    Ok(())
}
#[test]
fn validate_command_runs_on_valid_workflow() -> Result<(), Box<dyn Error>> {
    let workflow_path = format!("{}/target/vb-nf2u-test-workflow.yaml", WORKSPACE_ROOT);
    let content = "version: velvet-ballistics/v1\nname: nf2u_test\nwhen:\n  manual: {}\nsteps:\n  - id: hello\n    set:\n      output: msg\n      value: \"1\"\n  - id: done\n    finish:\n      result: msg\n";
    std::fs::write(&workflow_path, content)?;

    let output = run_cli(&["validate", &workflow_path])?;
    ensure!(
        output.success(),
        "validate should succeed: {}",
        output.all_output()
    )?;
    Ok(())
}

#[test]
fn removed_codegen_ui_crates_are_not_workspace_members() -> Result<(), Box<dyn Error>> {
    let cargo_toml = std::fs::read_to_string(format!("{}/Cargo.toml", WORKSPACE_ROOT))?;

    ensure!(
        !cargo_toml.contains("\"crates/vb_codegen\""),
        "vb_codegen should not be a workspace member"
    )?;
    ensure!(
        !cargo_toml.contains("\"crates/vb_ui_model\""),
        "vb_ui_model should not be a workspace member"
    )?;
    ensure!(
        !cargo_toml.contains("\"crates/vb_ui_makepad\""),
        "vb_ui_makepad should not be a workspace member"
    )?;

    ensure!(
        cargo_toml.contains("\"crates/vb_core\""),
        "vb_core must be a member"
    )?;
    ensure!(
        cargo_toml.contains("\"crates/vb_runtime\""),
        "vb_runtime must be a member"
    )?;
    ensure!(
        cargo_toml.contains("\"crates/velvet_ballistics\""),
        "velvet_ballistics must be a member"
    )?;
    Ok(())
}
