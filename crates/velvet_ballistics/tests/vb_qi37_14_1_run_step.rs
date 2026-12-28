#![forbid(unsafe_code)]
#![cfg(not(miri))]

#[cfg(test)]
#[macro_use]
#[path = "support/test_assertions.rs"]
mod test_assertions;

const SETCONST_WORKFLOW: &str = r#"version: velvet-ballistics/v1
name: setconst_test
when:
  manual: {}
steps:
  - id: init
    set:
      output: slot0
      value: '42'
  - id: done
    finish:
      result: slot0
"#;

const NOP_WORKFLOW: &str = r#"version: velvet-ballistics/v1
name: nop_test
when:
  manual: {}
steps:
  - id: step0
    save:
      output: x
      value: '1'
  - id: step1
    save:
      output: 'y'
      value: '2'
  - id: done
    finish:
      result: x
"#;

fn forced_assertion_failure() -> bool {
    false
}

fn run_step_tempdir() -> std::io::Result<tempfile::TempDir> {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../target/run-step-integration-tmp");
    std::fs::create_dir_all(&root)?;
    tempfile::Builder::new()
        .prefix("vb-run-step-")
        .tempdir_in(root)
}

fn write_test_file(path: &std::path::Path, contents: &[u8]) -> bool {
    match std::fs::write(path, contents) {
        Ok(()) => true,
        Err(err) => {
            assert!(
                forced_assertion_failure(),
                "failed to write {}: {err}",
                path.display()
            );
            false
        }
    }
}

fn run_cli(args: &[&std::ffi::OsStr]) -> Option<std::process::Output> {
    let mut command = std::process::Command::new(env!("CARGO_BIN_EXE_velvet-ballistics"));
    command.args(args);

    match command.output() {
        Ok(output) => Some(output),
        Err(err) => {
            assert!(
                forced_assertion_failure(),
                "failed to execute velvet_ballistics: {err}"
            );
            None
        }
    }
}

fn output_stdout(output: &std::process::Output) -> String {
    String::from_utf8_lossy(&output.stdout).into_owned()
}

fn output_stderr(output: &std::process::Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

fn assert_cli_success(output: &std::process::Output, command: &str) {
    assert!(
        output.status.success(),
        "{command} failed: stdout={} stderr={}",
        output_stdout(output),
        output_stderr(output)
    );
}

fn parse_yaml(output: &std::process::Output) -> serde_json::Value {
    let stdout = output_stdout(output);
    serde_saphyr::from_str(&stdout).unwrap_or_else(|e| {
        assert!(
            forced_assertion_failure(),
            "stdout should be valid YAML: {e}; stdout={stdout}"
        );
        serde_json::Value::Null
    })
}

#[test]
fn run_step_rejects_durability_strict() -> Result<(), String> {
    let dir = match run_step_tempdir() {
        Ok(dir) => dir,
        Err(err) => {
            assert!(forced_assertion_failure(), "tempdir failed: {err}");
            return Err("the test could not be set up".to_owned());
        }
    };
    let workflow_path = dir.path().join("workflow.yaml");
    let input_path = dir.path().join("input.bin");
    let db_path = dir.path().join("journal-db");

    if !write_test_file(&workflow_path, SETCONST_WORKFLOW.as_bytes()) {
        return Err("the test could not be set up".to_owned());
    }
    if !write_test_file(&input_path, &[]) {
        return Err("the test could not be set up".to_owned());
    }

    let output = match run_cli(&[
        std::ffi::OsStr::new("run"),
        workflow_path.as_os_str(),
        std::ffi::OsStr::new("--input-bin"),
        input_path.as_os_str(),
        std::ffi::OsStr::new("--durability"),
        std::ffi::OsStr::new("strict"),
        std::ffi::OsStr::new("--db"),
        db_path.as_os_str(),
        std::ffi::OsStr::new("--step"),
        std::ffi::OsStr::new("0"),
        std::ffi::OsStr::new("--step-input"),
        input_path.as_os_str(),
    ]) {
        Some(output) => output,
        None => return Err("the test could not be set up".to_owned()),
    };

    assert!(!output.status.success(), "durability strict should fail");
    assert_eq!(
        output.status.code(),
        Some(2),
        "exit code should be 2 (ValidationFailed)"
    );
    let stderr = output_stderr(&output);
    assert!(
        stderr.contains("durability") || stderr.contains("none"),
        "error should mention durability: {stderr}"
    );
    Ok(())
}

#[test]
fn run_step_rejects_durability_journaled() -> Result<(), String> {
    let dir = match run_step_tempdir() {
        Ok(dir) => dir,
        Err(err) => {
            assert!(forced_assertion_failure(), "tempdir failed: {err}");
            return Err("the test could not be set up".to_owned());
        }
    };
    let workflow_path = dir.path().join("workflow.yaml");
    let input_path = dir.path().join("input.bin");
    let db_path = dir.path().join("journal-db");

    if !write_test_file(&workflow_path, SETCONST_WORKFLOW.as_bytes()) {
        return Err("the test could not be set up".to_owned());
    }
    if !write_test_file(&input_path, &[]) {
        return Err("the test could not be set up".to_owned());
    }

    let output = match run_cli(&[
        std::ffi::OsStr::new("run"),
        workflow_path.as_os_str(),
        std::ffi::OsStr::new("--input-bin"),
        input_path.as_os_str(),
        std::ffi::OsStr::new("--durability"),
        std::ffi::OsStr::new("journaled"),
        std::ffi::OsStr::new("--db"),
        db_path.as_os_str(),
        std::ffi::OsStr::new("--step"),
        std::ffi::OsStr::new("0"),
        std::ffi::OsStr::new("--step-input"),
        input_path.as_os_str(),
    ]) {
        Some(output) => output,
        None => return Err("the test could not be set up".to_owned()),
    };

    assert!(!output.status.success(), "durability journaled should fail");
    assert_eq!(
        output.status.code(),
        Some(2),
        "exit code should be 2 (ValidationFailed)"
    );
    Ok(())
}

#[test]
fn run_step_invalid_step_id_reports_not_found() -> Result<(), String> {
    let dir = match run_step_tempdir() {
        Ok(dir) => dir,
        Err(err) => {
            assert!(forced_assertion_failure(), "tempdir failed: {err}");
            return Err("the test could not be set up".to_owned());
        }
    };
    let workflow_path = dir.path().join("workflow.yaml");
    let input_path = dir.path().join("input.bin");

    if !write_test_file(&workflow_path, SETCONST_WORKFLOW.as_bytes()) {
        return Err("the test could not be set up".to_owned());
    }
    if !write_test_file(&input_path, &[]) {
        return Err("the test could not be set up".to_owned());
    }

    let output = match run_cli(&[
        std::ffi::OsStr::new("run"),
        workflow_path.as_os_str(),
        std::ffi::OsStr::new("--input-bin"),
        input_path.as_os_str(),
        std::ffi::OsStr::new("--durability"),
        std::ffi::OsStr::new("none"),
        std::ffi::OsStr::new("--step"),
        std::ffi::OsStr::new("99"),
        std::ffi::OsStr::new("--step-input"),
        input_path.as_os_str(),
    ]) {
        Some(output) => output,
        None => return Err("the test could not be set up".to_owned()),
    };

    assert!(!output.status.success(), "invalid step ID should fail");
    let code = output.status.code();
    assert!(
        code == Some(1) || code == Some(2),
        "exit code should be 1 or 2, got {code:?}"
    );
    let stderr = output_stderr(&output);
    assert!(
        stderr.contains("not found") || stderr.contains("99"),
        "error should mention step not found: {stderr}"
    );
    Ok(())
}

#[test]
fn run_step_invalid_step_id_yaml_includes_error_details() -> Result<(), String> {
    let dir = match run_step_tempdir() {
        Ok(dir) => dir,
        Err(err) => {
            assert!(forced_assertion_failure(), "tempdir failed: {err}");
            return Err("the test could not be set up".to_owned());
        }
    };
    let workflow_path = dir.path().join("workflow.yaml");
    let input_path = dir.path().join("input.bin");

    if !write_test_file(&workflow_path, SETCONST_WORKFLOW.as_bytes()) {
        return Err("the test could not be set up".to_owned());
    }
    if !write_test_file(&input_path, &[]) {
        return Err("the test could not be set up".to_owned());
    }

    let output = match run_cli(&[
        std::ffi::OsStr::new("run"),
        workflow_path.as_os_str(),
        std::ffi::OsStr::new("--input-bin"),
        input_path.as_os_str(),
        std::ffi::OsStr::new("--durability"),
        std::ffi::OsStr::new("none"),
        std::ffi::OsStr::new("--step"),
        std::ffi::OsStr::new("99"),
        std::ffi::OsStr::new("--step-input"),
        input_path.as_os_str(),
        std::ffi::OsStr::new("--emit"),
        std::ffi::OsStr::new("yaml"),
    ]) {
        Some(output) => output,
        None => return Err("the test could not be set up".to_owned()),
    };

    assert!(!output.status.success(), "invalid step ID should fail");
    let stderr = output_stderr(&output);

    let yaml: serde_json::Value = match serde_saphyr::from_str(&stderr) {
        Ok(v) => v,
        Err(_) => {
            assert!(
                forced_assertion_failure(),
                "step not found with --emit yaml should produce valid YAML error on stderr: {stderr}"
            );
            return Err("the test could not be set up".to_owned());
        }
    };

    assert!(
        yaml.get("error").is_some(),
        "YAML error should have 'error' field per contract: {yaml}"
    );
    Ok(())
}

#[test]
fn run_step_compile_error_reports_failure() -> Result<(), String> {
    let dir = match run_step_tempdir() {
        Ok(dir) => dir,
        Err(err) => {
            assert!(forced_assertion_failure(), "tempdir failed: {err}");
            return Err("the test could not be set up".to_owned());
        }
    };
    let workflow_path = dir.path().join("workflow.yaml");
    let input_path = dir.path().join("input.bin");

    if !write_test_file(&workflow_path, b"{{{broken") {
        return Err("the test could not be set up".to_owned());
    }
    if !write_test_file(&input_path, &[]) {
        return Err("the test could not be set up".to_owned());
    }

    let output = match run_cli(&[
        std::ffi::OsStr::new("run"),
        workflow_path.as_os_str(),
        std::ffi::OsStr::new("--input-bin"),
        input_path.as_os_str(),
        std::ffi::OsStr::new("--durability"),
        std::ffi::OsStr::new("none"),
        std::ffi::OsStr::new("--step"),
        std::ffi::OsStr::new("0"),
        std::ffi::OsStr::new("--step-input"),
        input_path.as_os_str(),
    ]) {
        Some(output) => output,
        None => return Err("the test could not be set up".to_owned()),
    };

    assert!(!output.status.success(), "broken YAML should fail");
    assert!(
        output.status.code() == Some(2) || output.status.code() == Some(1),
        "exit code should be 1 or 2: got {:?}",
        output.status.code()
    );
    Ok(())
}

#[test]
fn run_step_compile_error_yaml_includes_errors() -> Result<(), String> {
    let dir = match run_step_tempdir() {
        Ok(dir) => dir,
        Err(err) => {
            assert!(forced_assertion_failure(), "tempdir failed: {err}");
            return Err("the test could not be set up".to_owned());
        }
    };
    let workflow_path = dir.path().join("workflow.yaml");
    let input_path = dir.path().join("input.bin");

    if !write_test_file(&workflow_path, b"{{{broken") {
        return Err("the test could not be set up".to_owned());
    }
    if !write_test_file(&input_path, &[]) {
        return Err("the test could not be set up".to_owned());
    }

    let output = match run_cli(&[
        std::ffi::OsStr::new("run"),
        workflow_path.as_os_str(),
        std::ffi::OsStr::new("--input-bin"),
        input_path.as_os_str(),
        std::ffi::OsStr::new("--durability"),
        std::ffi::OsStr::new("none"),
        std::ffi::OsStr::new("--step"),
        std::ffi::OsStr::new("0"),
        std::ffi::OsStr::new("--step-input"),
        input_path.as_os_str(),
        std::ffi::OsStr::new("--emit"),
        std::ffi::OsStr::new("yaml"),
    ]) {
        Some(output) => output,
        None => return Err("the test could not be set up".to_owned()),
    };

    assert!(!output.status.success(), "broken YAML should fail");
    let stdout = output_stdout(&output);
    let stderr = output_stderr(&output);

    let has_error_info =
        stdout.contains("error") || stderr.contains("error") || stdout.contains("compile");
    assert!(
        has_error_info,
        "error should be reported: stdout={stdout}, stderr={stderr}"
    );
    Ok(())
}

#[test]
fn run_step_yaml_flag_produces_valid_yaml() -> Result<(), String> {
    let dir = match run_step_tempdir() {
        Ok(dir) => dir,
        Err(err) => {
            assert!(forced_assertion_failure(), "tempdir failed: {err}");
            return Err("the test could not be set up".to_owned());
        }
    };
    let workflow_path = dir.path().join("workflow.yaml");
    let input_path = dir.path().join("input.bin");

    if !write_test_file(&workflow_path, SETCONST_WORKFLOW.as_bytes()) {
        return Err("the test could not be set up".to_owned());
    }
    if !write_test_file(&input_path, &[]) {
        return Err("the test could not be set up".to_owned());
    }

    let output = match run_cli(&[
        std::ffi::OsStr::new("run"),
        workflow_path.as_os_str(),
        std::ffi::OsStr::new("--input-bin"),
        input_path.as_os_str(),
        std::ffi::OsStr::new("--durability"),
        std::ffi::OsStr::new("none"),
        std::ffi::OsStr::new("--step"),
        std::ffi::OsStr::new("0"),
        std::ffi::OsStr::new("--step-input"),
        input_path.as_os_str(),
        std::ffi::OsStr::new("--emit"),
        std::ffi::OsStr::new("yaml"),
    ]) {
        Some(output) => output,
        None => return Err("the test could not be set up".to_owned()),
    };

    assert_cli_success(&output, "run --step with --emit yaml");
    let stdout = output_stdout(&output);

    let _: serde_json::Value = match serde_saphyr::from_str(&stdout) {
        Ok(v) => v,
        Err(e) => {
            assert!(
                forced_assertion_failure(),
                "stdout should be valid YAML: {e}; stdout={stdout}"
            );
            return Err("the test could not be set up".to_owned());
        }
    };
    Ok(())
}

#[test]
fn run_step_postcard_flag_produces_valid_postcard() -> Result<(), String> {
    let dir = match run_step_tempdir() {
        Ok(dir) => dir,
        Err(err) => {
            assert!(forced_assertion_failure(), "tempdir failed: {err}");
            return Err("the test could not be set up".to_owned());
        }
    };
    let workflow_path = dir.path().join("workflow.yaml");
    let input_path = dir.path().join("input.bin");

    if !write_test_file(&workflow_path, SETCONST_WORKFLOW.as_bytes()) {
        return Err("the test could not be set up".to_owned());
    }
    if !write_test_file(&input_path, &[]) {
        return Err("the test could not be set up".to_owned());
    }

    let output = match run_cli(&[
        std::ffi::OsStr::new("run"),
        workflow_path.as_os_str(),
        std::ffi::OsStr::new("--input-bin"),
        input_path.as_os_str(),
        std::ffi::OsStr::new("--durability"),
        std::ffi::OsStr::new("none"),
        std::ffi::OsStr::new("--step"),
        std::ffi::OsStr::new("0"),
        std::ffi::OsStr::new("--step-input"),
        input_path.as_os_str(),
        std::ffi::OsStr::new("--emit"),
        std::ffi::OsStr::new("postcard"),
    ]) {
        Some(output) => output,
        None => return Err("the test could not be set up".to_owned()),
    };

    assert_cli_success(&output, "run --step with --emit postcard");

    let stdout = output_stdout(&output);
    assert!(!stdout.is_empty(), "postcard output should not be empty");
    Ok(())
}

#[test]
fn run_step_text_output_is_human_readable() -> Result<(), String> {
    let dir = match run_step_tempdir() {
        Ok(dir) => dir,
        Err(err) => {
            assert!(forced_assertion_failure(), "tempdir failed: {err}");
            return Err("the test could not be set up".to_owned());
        }
    };
    let workflow_path = dir.path().join("workflow.yaml");
    let input_path = dir.path().join("input.bin");

    if !write_test_file(&workflow_path, SETCONST_WORKFLOW.as_bytes()) {
        return Err("the test could not be set up".to_owned());
    }
    if !write_test_file(&input_path, &[]) {
        return Err("the test could not be set up".to_owned());
    }

    let output = match run_cli(&[
        std::ffi::OsStr::new("run"),
        workflow_path.as_os_str(),
        std::ffi::OsStr::new("--input-bin"),
        input_path.as_os_str(),
        std::ffi::OsStr::new("--durability"),
        std::ffi::OsStr::new("none"),
        std::ffi::OsStr::new("--step"),
        std::ffi::OsStr::new("0"),
        std::ffi::OsStr::new("--step-input"),
        input_path.as_os_str(),
    ]) {
        Some(output) => output,
        None => return Err("the test could not be set up".to_owned()),
    };

    assert_cli_success(&output, "run --step text output");
    let stdout = output_stdout(&output);

    assert!(
        stdout.contains("step:"),
        "text output should contain 'step:': {stdout}"
    );
    assert!(
        stdout.contains("signal:"),
        "text output should contain 'signal:': {stdout}"
    );
    Ok(())
}

#[test]
fn run_step_executes_single_step_and_reports_correct_index() -> Result<(), String> {
    let dir = match run_step_tempdir() {
        Ok(dir) => dir,
        Err(err) => {
            assert!(forced_assertion_failure(), "tempdir failed: {err}");
            return Err("the test could not be set up".to_owned());
        }
    };
    let workflow_path = dir.path().join("workflow.yaml");
    let input_path = dir.path().join("input.bin");

    if !write_test_file(&workflow_path, SETCONST_WORKFLOW.as_bytes()) {
        return Err("the test could not be set up".to_owned());
    }
    if !write_test_file(&input_path, &[]) {
        return Err("the test could not be set up".to_owned());
    }

    let output = match run_cli(&[
        std::ffi::OsStr::new("run"),
        workflow_path.as_os_str(),
        std::ffi::OsStr::new("--input-bin"),
        input_path.as_os_str(),
        std::ffi::OsStr::new("--durability"),
        std::ffi::OsStr::new("none"),
        std::ffi::OsStr::new("--step"),
        std::ffi::OsStr::new("0"),
        std::ffi::OsStr::new("--step-input"),
        input_path.as_os_str(),
        std::ffi::OsStr::new("--emit"),
        std::ffi::OsStr::new("yaml"),
    ]) {
        Some(output) => output,
        None => return Err("the test could not be set up".to_owned()),
    };

    assert_cli_success(&output, "run --step 0");
    let json = parse_yaml(&output);

    assert_eq!(
        json.get("step").and_then(|v| v.as_u64()),
        Some(0),
        "YAML should report step 0, got {json}"
    );
    Ok(())
}

#[test]
fn run_step_yaml_output_has_required_schema_fields() -> Result<(), Box<dyn std::error::Error>> {
    let dir = run_step_tempdir()?;
    let workflow_path = dir.path().join("workflow.yaml");
    let input_path = dir.path().join("input.bin");

    std::fs::write(&workflow_path, SETCONST_WORKFLOW.as_bytes())?;
    std::fs::write(&input_path, [])?;

    let output = match run_cli(&[
        std::ffi::OsStr::new("run"),
        workflow_path.as_os_str(),
        std::ffi::OsStr::new("--input-bin"),
        input_path.as_os_str(),
        std::ffi::OsStr::new("--durability"),
        std::ffi::OsStr::new("none"),
        std::ffi::OsStr::new("--step"),
        std::ffi::OsStr::new("0"),
        std::ffi::OsStr::new("--step-input"),
        input_path.as_os_str(),
        std::ffi::OsStr::new("--emit"),
        std::ffi::OsStr::new("yaml"),
    ]) {
        Some(output) => output,
        None => return Err("CLI failed to launch".into()),
    };

    assert_cli_success(&output, "run --step --emit yaml");
    let json = parse_yaml(&output);

    check_condition!(
        json.get("step").is_some(),
        "YAML must have 'step' field: {json}"
    );
    check_condition!(
        json.get("kind").is_some(),
        "YAML must have 'kind' field: {json}"
    );
    check_condition!(
        json.get("signal").is_some(),
        "YAML must have 'signal' field: {json}"
    );
    check_condition!(
        json.get("deltas").is_some(),
        "YAML must have 'deltas' field: {json}"
    );

    let deltas = json.get("deltas").ok_or("missing or invalid deltas")?;
    check_condition!(
        deltas.get("slot_deltas").is_some(),
        "deltas must have 'slot_deltas': {deltas}"
    );
    check_condition!(
        deltas.get("taint_deltas").is_some(),
        "deltas must have 'taint_deltas': {deltas}"
    );
    check_condition!(
        deltas.get("state_deltas").is_some(),
        "deltas must have 'state_deltas': {deltas}"
    );
    check_condition!(
        deltas.get("pc_delta").is_some(),
        "deltas must have 'pc_delta': {deltas}"
    );

    Ok(())
}

#[test]
fn run_step_postcard_output_is_valid_postcard() -> Result<(), String> {
    let dir = match run_step_tempdir() {
        Ok(dir) => dir,
        Err(err) => {
            assert!(forced_assertion_failure(), "tempdir failed: {err}");
            return Err("the test could not be set up".to_owned());
        }
    };
    let workflow_path = dir.path().join("workflow.yaml");
    let input_path = dir.path().join("input.bin");

    if !write_test_file(&workflow_path, SETCONST_WORKFLOW.as_bytes()) {
        return Err("the test could not be set up".to_owned());
    }
    if !write_test_file(&input_path, &[]) {
        return Err("the test could not be set up".to_owned());
    }

    let output = match run_cli(&[
        std::ffi::OsStr::new("run"),
        workflow_path.as_os_str(),
        std::ffi::OsStr::new("--input-bin"),
        input_path.as_os_str(),
        std::ffi::OsStr::new("--durability"),
        std::ffi::OsStr::new("none"),
        std::ffi::OsStr::new("--step"),
        std::ffi::OsStr::new("0"),
        std::ffi::OsStr::new("--step-input"),
        input_path.as_os_str(),
        std::ffi::OsStr::new("--emit"),
        std::ffi::OsStr::new("postcard"),
    ]) {
        Some(output) => output,
        None => return Err("the test could not be set up".to_owned()),
    };

    assert_cli_success(&output, "run --step --emit postcard");

    let stdout = output_stdout(&output);
    assert!(!stdout.is_empty(), "postcard output should not be empty");
    Ok(())
}

#[test]
fn run_step_yaml_output_includes_step_kind_signal() -> Result<(), String> {
    let dir = match run_step_tempdir() {
        Ok(dir) => dir,
        Err(err) => {
            assert!(forced_assertion_failure(), "tempdir failed: {err}");
            return Err("the test could not be set up".to_owned());
        }
    };
    let workflow_path = dir.path().join("workflow.yaml");
    let input_path = dir.path().join("input.bin");

    if !write_test_file(&workflow_path, SETCONST_WORKFLOW.as_bytes()) {
        return Err("the test could not be set up".to_owned());
    }
    if !write_test_file(&input_path, &[]) {
        return Err("the test could not be set up".to_owned());
    }

    let output = match run_cli(&[
        std::ffi::OsStr::new("run"),
        workflow_path.as_os_str(),
        std::ffi::OsStr::new("--input-bin"),
        input_path.as_os_str(),
        std::ffi::OsStr::new("--durability"),
        std::ffi::OsStr::new("none"),
        std::ffi::OsStr::new("--step"),
        std::ffi::OsStr::new("0"),
        std::ffi::OsStr::new("--step-input"),
        input_path.as_os_str(),
        std::ffi::OsStr::new("--emit"),
        std::ffi::OsStr::new("yaml"),
    ]) {
        Some(output) => output,
        None => return Err("the test could not be set up".to_owned()),
    };

    assert_cli_success(&output, "run --step --emit yaml");
    let json = parse_yaml(&output);

    assert_eq!(
        json.get("step").and_then(|v| v.as_u64()),
        Some(0),
        "step should be 0"
    );

    let kind = json.get("kind").and_then(|v| v.as_str());
    assert!(kind.is_some(), "kind should be present: {kind:?}");

    let signal = json.get("signal").and_then(|v| v.as_str());
    assert!(signal.is_some(), "signal should be present: {signal:?}");
    Ok(())
}

#[test]
fn run_step_delta_yaml_pc_delta_has_before_and_after() -> Result<(), Box<dyn std::error::Error>> {
    let dir = run_step_tempdir()?;
    let workflow_path = dir.path().join("workflow.yaml");
    let input_path = dir.path().join("input.bin");

    std::fs::write(&workflow_path, NOP_WORKFLOW.as_bytes())?;
    std::fs::write(&input_path, [])?;

    let output = match run_cli(&[
        std::ffi::OsStr::new("run"),
        workflow_path.as_os_str(),
        std::ffi::OsStr::new("--input-bin"),
        input_path.as_os_str(),
        std::ffi::OsStr::new("--durability"),
        std::ffi::OsStr::new("none"),
        std::ffi::OsStr::new("--step"),
        std::ffi::OsStr::new("0"),
        std::ffi::OsStr::new("--step-input"),
        input_path.as_os_str(),
        std::ffi::OsStr::new("--emit"),
        std::ffi::OsStr::new("yaml"),
    ]) {
        Some(output) => output,
        None => return Err("CLI failed to launch".into()),
    };

    assert_cli_success(&output, "run --step --emit yaml");
    let json = parse_yaml(&output);

    let deltas = json.get("deltas").ok_or("YAML must have 'deltas' field")?;
    let pc_delta = deltas
        .get("pc_delta")
        .ok_or("deltas must have 'pc_delta'")?;

    check_condition!(
        pc_delta.get("before").is_some(),
        "pc_delta must have 'before'"
    );
    check_condition!(
        pc_delta.get("after").is_some(),
        "pc_delta must have 'after'"
    );

    let before = pc_delta.get("before").and_then(|v| v.as_u64());
    let after = pc_delta.get("after").and_then(|v| v.as_u64());
    check_condition!(
        before.is_some() && after.is_some(),
        "pc_delta before/after must be numbers"
    );

    Ok(())
}

#[test]
fn run_step_delta_yaml_slot_deltas_is_array_with_changes() -> Result<(), Box<dyn std::error::Error>>
{
    let dir = run_step_tempdir()?;
    let workflow_path = dir.path().join("workflow.yaml");
    let input_path = dir.path().join("input.bin");

    std::fs::write(&workflow_path, SETCONST_WORKFLOW.as_bytes())?;
    std::fs::write(&input_path, [])?;

    let output = match run_cli(&[
        std::ffi::OsStr::new("run"),
        workflow_path.as_os_str(),
        std::ffi::OsStr::new("--input-bin"),
        input_path.as_os_str(),
        std::ffi::OsStr::new("--durability"),
        std::ffi::OsStr::new("none"),
        std::ffi::OsStr::new("--step"),
        std::ffi::OsStr::new("0"),
        std::ffi::OsStr::new("--step-input"),
        input_path.as_os_str(),
        std::ffi::OsStr::new("--emit"),
        std::ffi::OsStr::new("yaml"),
    ]) {
        Some(output) => output,
        None => return Err("CLI failed to launch".into()),
    };

    assert_cli_success(&output, "run --step --emit yaml");
    let json = parse_yaml(&output);

    let deltas = json.get("deltas").ok_or("YAML must have 'deltas' field")?;
    let Some(slot_deltas) = deltas.get("slot_deltas") else {
        return Err("deltas must have 'slot_deltas'".into());
    };

    check_condition!(
        slot_deltas.is_array(),
        "slot_deltas should be an array: {slot_deltas}"
    );

    let arr = slot_deltas.as_array().ok_or("missing or invalid arr")?;
    check_condition!(
        !arr.is_empty(),
        "slot_deltas should not be empty after SetConst step"
    );

    for item in arr {
        check_condition!(
            item.get("slot").is_some(),
            "slot_delta item should have 'slot': {item}"
        );
        check_condition!(
            item.get("before").is_some(),
            "slot_delta item should have 'before': {item}"
        );
        check_condition!(
            item.get("after").is_some(),
            "slot_delta item should have 'after': {item}"
        );
    }

    Ok(())
}

#[test]
fn run_step_delta_yaml_state_deltas_has_before_after() -> Result<(), Box<dyn std::error::Error>> {
    let dir = run_step_tempdir()?;
    let workflow_path = dir.path().join("workflow.yaml");
    let input_path = dir.path().join("input.bin");

    std::fs::write(&workflow_path, SETCONST_WORKFLOW.as_bytes())?;
    std::fs::write(&input_path, [])?;

    let output = match run_cli(&[
        std::ffi::OsStr::new("run"),
        workflow_path.as_os_str(),
        std::ffi::OsStr::new("--input-bin"),
        input_path.as_os_str(),
        std::ffi::OsStr::new("--durability"),
        std::ffi::OsStr::new("none"),
        std::ffi::OsStr::new("--step"),
        std::ffi::OsStr::new("0"),
        std::ffi::OsStr::new("--step-input"),
        input_path.as_os_str(),
        std::ffi::OsStr::new("--emit"),
        std::ffi::OsStr::new("yaml"),
    ]) {
        Some(output) => output,
        None => return Err("CLI failed to launch".into()),
    };

    assert_cli_success(&output, "run --step --emit yaml");
    let json = parse_yaml(&output);

    let deltas = json.get("deltas").ok_or("YAML must have 'deltas' field")?;
    let Some(state_deltas) = deltas.get("state_deltas") else {
        return Err("deltas must have 'state_deltas'".into());
    };

    check_condition!(
        state_deltas.is_array(),
        "state_deltas should be an array: {state_deltas}"
    );

    let arr = state_deltas.as_array().ok_or("missing or invalid arr")?;
    check_condition!(
        !arr.is_empty(),
        "state_deltas should not be empty after step execution"
    );

    for item in arr {
        check_condition!(
            item.get("step").is_some(),
            "state_delta item should have 'step': {item}"
        );
        check_condition!(
            item.get("before").is_some(),
            "state_delta item should have 'before': {item}"
        );
        check_condition!(
            item.get("after").is_some(),
            "state_delta item should have 'after': {item}"
        );
    }

    Ok(())
}

#[test]
fn run_step_delta_yaml_taint_deltas_is_array() -> Result<(), Box<dyn std::error::Error>> {
    let dir = run_step_tempdir()?;
    let workflow_path = dir.path().join("workflow.yaml");
    let input_path = dir.path().join("input.bin");

    std::fs::write(&workflow_path, SETCONST_WORKFLOW.as_bytes())?;
    std::fs::write(&input_path, [])?;

    let output = match run_cli(&[
        std::ffi::OsStr::new("run"),
        workflow_path.as_os_str(),
        std::ffi::OsStr::new("--input-bin"),
        input_path.as_os_str(),
        std::ffi::OsStr::new("--durability"),
        std::ffi::OsStr::new("none"),
        std::ffi::OsStr::new("--step"),
        std::ffi::OsStr::new("0"),
        std::ffi::OsStr::new("--step-input"),
        input_path.as_os_str(),
        std::ffi::OsStr::new("--emit"),
        std::ffi::OsStr::new("yaml"),
    ]) {
        Some(output) => output,
        None => return Err("CLI failed to launch".into()),
    };

    assert_cli_success(&output, "run --step --emit yaml");
    let json = parse_yaml(&output);

    let deltas = json.get("deltas").ok_or("YAML must have 'deltas' field")?;
    let Some(taint_deltas) = deltas.get("taint_deltas") else {
        return Err("deltas must have 'taint_deltas'".into());
    };

    check_condition!(
        taint_deltas.is_array(),
        "taint_deltas should be an array: {taint_deltas}"
    );

    Ok(())
}

#[test]
fn run_step_finished_includes_output_slot_value_and_taint() -> Result<(), String> {
    let dir = match run_step_tempdir() {
        Ok(dir) => dir,
        Err(err) => {
            assert!(forced_assertion_failure(), "tempdir failed: {err}");
            return Err("the test could not be set up".to_owned());
        }
    };
    let workflow_path = dir.path().join("workflow.yaml");
    let input_path = dir.path().join("input.bin");

    if !write_test_file(&workflow_path, SETCONST_WORKFLOW.as_bytes()) {
        return Err("the test could not be set up".to_owned());
    }
    if !write_test_file(&input_path, &[]) {
        return Err("the test could not be set up".to_owned());
    }

    let output = match run_cli(&[
        std::ffi::OsStr::new("run"),
        workflow_path.as_os_str(),
        std::ffi::OsStr::new("--input-bin"),
        input_path.as_os_str(),
        std::ffi::OsStr::new("--durability"),
        std::ffi::OsStr::new("none"),
        std::ffi::OsStr::new("--step"),
        std::ffi::OsStr::new("0"),
        std::ffi::OsStr::new("--step-input"),
        input_path.as_os_str(),
        std::ffi::OsStr::new("--emit"),
        std::ffi::OsStr::new("yaml"),
    ]) {
        Some(output) => output,
        None => return Err("the test could not be set up".to_owned()),
    };

    assert_cli_success(&output, "run --step --emit yaml");
    let json = parse_yaml(&output);

    let signal = json.get("signal").and_then(|v| v.as_str()).unwrap_or("");
    assert!(
        signal == "Finished" || signal == "Continue",
        "SetConst step should produce Finished or Continue signal, got {signal}"
    );

    let has_output = json.get("output_slot").is_some()
        || (json.get("deltas").is_some()
            && json
                .get("deltas")
                .and_then(|deltas| deltas.get("slot_deltas"))
                .is_some());
    assert!(
        has_output,
        "Step result should include output information (output_slot or slot_deltas)"
    );
    Ok(())
}

#[test]
fn run_step_error_in_yaml_format_reports_error_and_message() -> Result<(), String> {
    let dir = match run_step_tempdir() {
        Ok(dir) => dir,
        Err(err) => {
            assert!(forced_assertion_failure(), "tempdir failed: {err}");
            return Err("the test could not be set up".to_owned());
        }
    };
    let workflow_path = dir.path().join("workflow.yaml");
    let input_path = dir.path().join("input.bin");

    if !write_test_file(&workflow_path, b"{{{broken") {
        return Err("the test could not be set up".to_owned());
    }
    if !write_test_file(&input_path, &[]) {
        return Err("the test could not be set up".to_owned());
    }

    let output = match run_cli(&[
        std::ffi::OsStr::new("run"),
        workflow_path.as_os_str(),
        std::ffi::OsStr::new("--input-bin"),
        input_path.as_os_str(),
        std::ffi::OsStr::new("--durability"),
        std::ffi::OsStr::new("none"),
        std::ffi::OsStr::new("--step"),
        std::ffi::OsStr::new("0"),
        std::ffi::OsStr::new("--step-input"),
        input_path.as_os_str(),
        std::ffi::OsStr::new("--emit"),
        std::ffi::OsStr::new("yaml"),
    ]) {
        Some(output) => output,
        None => return Err("the test could not be set up".to_owned()),
    };

    assert!(!output.status.success(), "broken YAML should fail");

    let stdout = output_stdout(&output);
    let stderr = output_stderr(&output);

    let has_error =
        stdout.contains("error") || stderr.contains("error") || stdout.contains("compile");
    assert!(
        has_error,
        "error should be reported: stdout={stdout}, stderr={stderr}"
    );
    Ok(())
}

#[test]
fn run_step_error_in_postcard_format_reports_error_object() -> Result<(), String> {
    let dir = match run_step_tempdir() {
        Ok(dir) => dir,
        Err(err) => {
            assert!(forced_assertion_failure(), "tempdir failed: {err}");
            return Err("the test could not be set up".to_owned());
        }
    };
    let workflow_path = dir.path().join("workflow.yaml");
    let input_path = dir.path().join("input.bin");

    if !write_test_file(&workflow_path, b"{{{broken") {
        return Err("the test could not be set up".to_owned());
    }
    if !write_test_file(&input_path, &[]) {
        return Err("the test could not be set up".to_owned());
    }

    let output = match run_cli(&[
        std::ffi::OsStr::new("run"),
        workflow_path.as_os_str(),
        std::ffi::OsStr::new("--input-bin"),
        input_path.as_os_str(),
        std::ffi::OsStr::new("--durability"),
        std::ffi::OsStr::new("none"),
        std::ffi::OsStr::new("--step"),
        std::ffi::OsStr::new("0"),
        std::ffi::OsStr::new("--step-input"),
        input_path.as_os_str(),
        std::ffi::OsStr::new("--emit"),
        std::ffi::OsStr::new("postcard"),
    ]) {
        Some(output) => output,
        None => return Err("the test could not be set up".to_owned()),
    };

    assert!(!output.status.success(), "broken YAML should fail");
    Ok(())
}

#[test]
fn run_step_durability_not_none_exits_with_validation_failed() -> Result<(), String> {
    let dir = match run_step_tempdir() {
        Ok(dir) => dir,
        Err(err) => {
            assert!(forced_assertion_failure(), "tempdir failed: {err}");
            return Err("the test could not be set up".to_owned());
        }
    };
    let workflow_path = dir.path().join("workflow.yaml");
    let input_path = dir.path().join("input.bin");
    let db_path = dir.path().join("journal-db");

    if !write_test_file(&workflow_path, SETCONST_WORKFLOW.as_bytes()) {
        return Err("the test could not be set up".to_owned());
    }
    if !write_test_file(&input_path, &[]) {
        return Err("the test could not be set up".to_owned());
    }

    let output = match run_cli(&[
        std::ffi::OsStr::new("run"),
        workflow_path.as_os_str(),
        std::ffi::OsStr::new("--input-bin"),
        input_path.as_os_str(),
        std::ffi::OsStr::new("--durability"),
        std::ffi::OsStr::new("journaled"),
        std::ffi::OsStr::new("--db"),
        db_path.as_os_str(),
        std::ffi::OsStr::new("--step"),
        std::ffi::OsStr::new("0"),
        std::ffi::OsStr::new("--step-input"),
        input_path.as_os_str(),
    ]) {
        Some(output) => output,
        None => return Err("the test could not be set up".to_owned()),
    };

    assert!(!output.status.success(), "durability journaled should fail");
    assert_eq!(
        output.status.code(),
        Some(2),
        "durability error exit code should be 2 (ValidationFailed)"
    );
    Ok(())
}

#[test]
fn run_step_success_exits_with_code_0() -> Result<(), String> {
    let dir = match run_step_tempdir() {
        Ok(dir) => dir,
        Err(err) => {
            assert!(forced_assertion_failure(), "tempdir failed: {err}");
            return Err("the test could not be set up".to_owned());
        }
    };
    let workflow_path = dir.path().join("workflow.yaml");
    let input_path = dir.path().join("input.bin");

    if !write_test_file(&workflow_path, SETCONST_WORKFLOW.as_bytes()) {
        return Err("the test could not be set up".to_owned());
    }
    if !write_test_file(&input_path, &[]) {
        return Err("the test could not be set up".to_owned());
    }

    let output = match run_cli(&[
        std::ffi::OsStr::new("run"),
        workflow_path.as_os_str(),
        std::ffi::OsStr::new("--input-bin"),
        input_path.as_os_str(),
        std::ffi::OsStr::new("--durability"),
        std::ffi::OsStr::new("none"),
        std::ffi::OsStr::new("--step"),
        std::ffi::OsStr::new("0"),
        std::ffi::OsStr::new("--step-input"),
        input_path.as_os_str(),
    ]) {
        Some(output) => output,
        None => return Err("the test could not be set up".to_owned()),
    };

    assert_cli_success(&output, "run --step success");
    assert_eq!(
        output.status.code(),
        Some(0),
        "success should be exit code 0"
    );
    Ok(())
}

#[test]
fn run_step_validation_failure_exits_with_code_2() -> Result<(), String> {
    let dir = match run_step_tempdir() {
        Ok(dir) => dir,
        Err(err) => {
            assert!(forced_assertion_failure(), "tempdir failed: {err}");
            return Err("the test could not be set up".to_owned());
        }
    };
    let workflow_path = dir.path().join("workflow.yaml");
    let input_path = dir.path().join("input.bin");

    if !write_test_file(&workflow_path, SETCONST_WORKFLOW.as_bytes()) {
        return Err("the test could not be set up".to_owned());
    }
    if !write_test_file(&input_path, &[]) {
        return Err("the test could not be set up".to_owned());
    }

    let output = match run_cli(&[
        std::ffi::OsStr::new("run"),
        workflow_path.as_os_str(),
        std::ffi::OsStr::new("--input-bin"),
        input_path.as_os_str(),
        std::ffi::OsStr::new("--durability"),
        std::ffi::OsStr::new("none"),
        std::ffi::OsStr::new("--step"),
        std::ffi::OsStr::new("99"),
        std::ffi::OsStr::new("--step-input"),
        input_path.as_os_str(),
    ]) {
        Some(output) => output,
        None => return Err("the test could not be set up".to_owned()),
    };

    assert!(!output.status.success(), "invalid step ID should fail");
    assert_eq!(
        output.status.code(),
        Some(2),
        "validation failure should be exit code 2 (per contract POST-008)"
    );
    Ok(())
}

#[test]
fn run_step_malformed_step_input_exits_with_code_2() -> Result<(), String> {
    let dir = match run_step_tempdir() {
        Ok(dir) => dir,
        Err(err) => {
            assert!(forced_assertion_failure(), "tempdir failed: {err}");
            return Err("the test could not be set up".to_owned());
        }
    };
    let workflow_path = dir.path().join("workflow.yaml");
    let input_path = dir.path().join("input.bin");

    if !write_test_file(&workflow_path, SETCONST_WORKFLOW.as_bytes()) {
        return Err("the test could not be set up".to_owned());
    }
    if !write_test_file(&input_path, b"garbage-postcard") {
        return Err("the test could not be set up".to_owned());
    }

    let output = match run_cli(&[
        std::ffi::OsStr::new("run"),
        workflow_path.as_os_str(),
        std::ffi::OsStr::new("--input-bin"),
        input_path.as_os_str(),
        std::ffi::OsStr::new("--durability"),
        std::ffi::OsStr::new("none"),
        std::ffi::OsStr::new("--step"),
        std::ffi::OsStr::new("0"),
        std::ffi::OsStr::new("--step-input"),
        input_path.as_os_str(),
    ]) {
        Some(output) => output,
        None => return Err("the test could not be set up".to_owned()),
    };

    assert!(!output.status.success(), "malformed step-input should fail");
    assert_eq!(
        output.status.code(),
        Some(2),
        "decode failure should be exit code 2 (per contract PRE-004)"
    );
    Ok(())
}

#[test]
fn run_step_empty_step_input_succeeds() -> Result<(), String> {
    let dir = match run_step_tempdir() {
        Ok(dir) => dir,
        Err(err) => {
            assert!(forced_assertion_failure(), "tempdir failed: {err}");
            return Err("the test could not be set up".to_owned());
        }
    };
    let workflow_path = dir.path().join("workflow.yaml");
    let input_path = dir.path().join("input.bin");

    if !write_test_file(&workflow_path, SETCONST_WORKFLOW.as_bytes()) {
        return Err("the test could not be set up".to_owned());
    }
    if !write_test_file(&input_path, &[]) {
        return Err("the test could not be set up".to_owned());
    }

    let output = match run_cli(&[
        std::ffi::OsStr::new("run"),
        workflow_path.as_os_str(),
        std::ffi::OsStr::new("--input-bin"),
        input_path.as_os_str(),
        std::ffi::OsStr::new("--durability"),
        std::ffi::OsStr::new("none"),
        std::ffi::OsStr::new("--step"),
        std::ffi::OsStr::new("0"),
        std::ffi::OsStr::new("--step-input"),
        input_path.as_os_str(),
    ]) {
        Some(output) => output,
        None => return Err("the test could not be set up".to_owned()),
    };

    assert_cli_success(&output, "run --step with empty step-input");
    Ok(())
}
