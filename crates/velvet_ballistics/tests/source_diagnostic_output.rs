#![forbid(unsafe_code)]
#![cfg(not(miri))]
//! CLI integration tests for source-aware diagnostics on the `validate`,
//! `compile`, `run`, and `verify` failure surfaces.
//!
//! These tests drive the real binary and pin the consumer-visible contract:
//! - failure exit codes and stderr routing are preserved;
//! - existing error labels ("YAML parse error", "compile error") survive;
//! - text mode appends labeled diagnostic blocks;
//! - structured modes keep the failure envelope fields and add an additive
//!   `diagnostics` array with code, path, span, message, repair, explanation;
//! - envelopes without diagnostics gain no `diagnostics` field;
//! - success paths are untouched.

use std::ffi::OsStr;
use std::process::Output;

#[path = "../src/cli_postcard.rs"]
mod cli_postcard;

/// Malformed YAML that fails the strict parse phase (exit code 2).
const MALFORMED_YAML: &str = r#"version: velvet-ballistics/v1
name: bad_workflow
when:
  manual: {}
steps:
  - id: broken
    set:
      output: result
      value: "1"
    # This YAML is missing required fields and has invalid syntax
    invalid indentation here
"#;

/// Valid workflow skeleton whose undefined step reference fails compilation
/// (exit code 2 for `validate`/`verify`, 3 for `compile`/`run`).
const UNDEFINED_REFERENCE_WORKFLOW: &str = r#"version: velvet-ballistics/v1
name: bad_ref_test
when:
  manual: {}
steps:
  - id: greet
    save:
      output: greeting
      value: $steps.nonexistent
  - id: done
    finish:
      result: greeting
"#;

/// Minimal valid workflow for success-path checks.
const VALID_WORKFLOW: &str = r#"version: velvet-ballistics/v1
name: cli_subprocess
when:
  manual: {}
steps:
  - id: build_result
    save:
      output: saved
      value: '42'
  - id: done
    finish:
      result: saved
"#;

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

fn cli_tempdir() -> Result<tempfile::TempDir, Box<dyn std::error::Error>> {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../target/source-diagnostic-tmp");
    std::fs::create_dir_all(&root)?;
    tempfile::Builder::new()
        .prefix("vb-diag-")
        .tempdir_in(root)
        .map_err(|err| err.to_string().into())
}

fn write_test_file(
    path: &std::path::Path,
    contents: &[u8],
) -> Result<(), Box<dyn std::error::Error>> {
    std::fs::write(path, contents)
        .map_err(|err| format!("failed to write {}: {err}", path.display()).into())
}

fn run_cli(args: &[&OsStr]) -> Result<Output, Box<dyn std::error::Error>> {
    let output = std::process::Command::new(env!("CARGO_BIN_EXE_velvet-ballistics"))
        .args(args)
        .output()?;
    Ok(output)
}

fn output_stdout(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).into_owned()
}

fn output_stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

fn require_str<'a>(
    value: &'a serde_json::Value,
    key: &str,
) -> Result<&'a str, Box<dyn std::error::Error>> {
    value
        .get(key)
        .and_then(|item| item.as_str())
        .ok_or_else(|| format!("missing string field {key}").into())
}

fn require_u64(value: &serde_json::Value, key: &str) -> Result<u64, Box<dyn std::error::Error>> {
    value
        .get(key)
        .and_then(|item| item.as_u64())
        .ok_or_else(|| format!("missing u64 field {key}").into())
}

fn parse_yaml_stderr(stderr: &str) -> Result<serde_json::Value, Box<dyn std::error::Error>> {
    serde_saphyr::from_str::<serde_json::Value>(stderr)
        .map_err(|err| err.to_string().into())
}

fn decode_postcard_stderr(stderr: &[u8]) -> Result<serde_json::Value, Box<dyn std::error::Error>> {
    let (_header, value) = cli_postcard::decode_postcard_json(stderr)?;
    Ok(value)
}

/// Asserts one diagnostic entry carries the full source-aware shape:
/// registered code, `$`-rooted path, 1-based span, message, repair, and
/// explanation.
fn assert_diagnostic_shape(
    diagnostic: &serde_json::Value,
) -> Result<(), Box<dyn std::error::Error>> {
    let code = require_str(diagnostic, "code")?;
    assert!(
        !code.is_empty(),
        "diagnostic code must be a registered symbolic name"
    );
    let path = require_str(diagnostic, "path")?;
    assert!(
        path.starts_with('$'),
        "diagnostic path must be YAML-rooted at $: {path}"
    );
    let span = diagnostic
        .get("span")
        .and_then(|item| item.as_object())
        .ok_or("diagnostic span must be an object")?;
    for key in ["line_start", "column_start", "line_end", "column_end"] {
        let number = span
            .get(key)
            .and_then(|item| item.as_u64())
            .ok_or_else(|| format!("span field {key} must be a number"))?;
        assert!(number >= 1, "span {key} must be 1-based, got {number}");
    }
    let _message = require_str(diagnostic, "message")?;
    let repair = diagnostic
        .get("repair")
        .and_then(|item| item.as_object())
        .ok_or("diagnostic repair must be an object")?;
    let kind = require_str(repair, "kind")?;
    assert!(
        !kind.is_empty(),
        "repair kind must be a registered symbolic name"
    );
    let repair_path = require_str(repair, "path")?;
    assert!(
        repair_path.starts_with('$'),
        "repair path must be YAML-rooted at $: {repair_path}"
    );
    match repair.get("value") {
        None | Some(serde_json::Value::Null) | Some(serde_json::Value::String(_)) => {}
        other => {
            return Err(format!("repair value must be null or string, got {other:?}").into());
        }
    }
    let _explanation = require_str(diagnostic, "explanation")?;
    Ok(())
}

/// Asserts a structured failure envelope preserves the standard fields and
/// carries a non-empty, well-formed `diagnostics` array.
fn assert_failure_envelope(
    value: &serde_json::Value,
    expected_error: &str,
    expected_exit_code: u64,
    message_contains: &str,
) -> Result<(), Box<dyn std::error::Error>> {
    assert_eq!(
        value.get("success").and_then(|item| item.as_bool()),
        Some(false),
        "failure envelope must report success=false"
    );
    assert_eq!(require_str(value, "error")?, expected_error);
    assert_eq!(require_u64(value, "exit_code")?, expected_exit_code);
    let message = require_str(value, "message")?;
    assert!(
        message.contains(message_contains),
        "envelope message must preserve the existing error label, got: {message}"
    );
    let diagnostics = value
        .get("diagnostics")
        .and_then(|item| item.as_array())
        .ok_or("failure envelope must carry a diagnostics array")?;
    assert!(
        !diagnostics.is_empty(),
        "source failures must produce at least one diagnostic"
    );
    for diagnostic in diagnostics {
        assert_diagnostic_shape(diagnostic)?;
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Text mode: labeled diagnostic blocks on the existing failure surfaces
// ---------------------------------------------------------------------------

#[test]
fn validate_text_malformed_yaml_emits_diagnostics() -> Result<(), Box<dyn std::error::Error>> {
    let dir = cli_tempdir()?;
    let workflow = dir.path().join("malformed.yaml");
    write_test_file(&workflow, MALFORMED_YAML.as_bytes())?;

    let output = run_cli(&[OsStr::new("validate"), workflow.as_os_str()])?;
    assert_eq!(
        output.status.code(),
        Some(2),
        "validate must preserve the ValidationFailed exit code"
    );
    assert_eq!(output_stdout(&output), "", "failure output must stay on stderr");
    let stderr = output_stderr(&output);
    assert!(
        stderr.contains("YAML parse error"),
        "existing parse error label must be preserved: {stderr}"
    );
    assert!(
        stderr.contains("source diagnostic:"),
        "text mode must emit diagnostic blocks: {stderr}"
    );
    assert!(
        stderr.contains("repair:"),
        "diagnostic blocks must include a repair hint: {stderr}"
    );
    assert!(
        stderr.contains("explanation:"),
        "diagnostic blocks must include an explanation: {stderr}"
    );
    Ok(())
}

#[test]
fn validate_text_undefined_reference_emits_diagnostics() -> Result<(), Box<dyn std::error::Error>>
{
    let dir = cli_tempdir()?;
    let workflow = dir.path().join("bad-ref.yaml");
    write_test_file(&workflow, UNDEFINED_REFERENCE_WORKFLOW.as_bytes())?;

    let output = run_cli(&[OsStr::new("validate"), workflow.as_os_str()])?;
    assert_eq!(output.status.code(), Some(2));
    let stderr = output_stderr(&output);
    assert!(
        stderr.contains("compile error"),
        "existing compile error label must be preserved: {stderr}"
    );
    assert!(
        stderr.contains("source diagnostic:"),
        "text mode must emit diagnostic blocks: {stderr}"
    );
    Ok(())
}

#[test]
fn compile_text_failure_emits_diagnostics() -> Result<(), Box<dyn std::error::Error>> {
    let dir = cli_tempdir()?;
    let workflow = dir.path().join("bad-ref.yaml");
    write_test_file(&workflow, UNDEFINED_REFERENCE_WORKFLOW.as_bytes())?;
    let out = dir.path().join("out.vbir");

    let output = run_cli(&[
        OsStr::new("compile"),
        workflow.as_os_str(),
        OsStr::new("--emit"),
        OsStr::new("ir"),
        OsStr::new("--out"),
        out.as_os_str(),
    ])?;
    assert_eq!(
        output.status.code(),
        Some(3),
        "compile must preserve the CompileFailed exit code"
    );
    let stderr = output_stderr(&output);
    assert!(
        stderr.contains("compile error"),
        "existing compile error label must be preserved: {stderr}"
    );
    assert!(
        stderr.contains("source diagnostic:"),
        "text mode must emit diagnostic blocks: {stderr}"
    );
    Ok(())
}

#[test]
fn run_text_failure_emits_diagnostics() -> Result<(), Box<dyn std::error::Error>> {
    let dir = cli_tempdir()?;
    let workflow = dir.path().join("bad-ref.yaml");
    write_test_file(&workflow, UNDEFINED_REFERENCE_WORKFLOW.as_bytes())?;
    let input_bin = dir.path().join("empty.bin");
    write_test_file(&input_bin, b"")?;

    let output = run_cli(&[
        OsStr::new("run"),
        workflow.as_os_str(),
        OsStr::new("--input-bin"),
        input_bin.as_os_str(),
        OsStr::new("--durability"),
        OsStr::new("none"),
    ])?;
    assert_eq!(output.status.code(), Some(3));
    let stderr = output_stderr(&output);
    assert!(
        stderr.contains("compile error"),
        "existing compile error label must be preserved: {stderr}"
    );
    assert!(
        stderr.contains("source diagnostic:"),
        "text mode must emit diagnostic blocks: {stderr}"
    );
    Ok(())
}

#[test]
fn verify_text_undefined_reference_emits_diagnostics() -> Result<(), Box<dyn std::error::Error>> {
    let dir = cli_tempdir()?;
    let workflow = dir.path().join("bad-ref.yaml");
    write_test_file(&workflow, UNDEFINED_REFERENCE_WORKFLOW.as_bytes())?;

    let output = run_cli(&[
        OsStr::new("verify"),
        OsStr::new("--profile"),
        OsStr::new("quick"),
        workflow.as_os_str(),
    ])?;
    assert_eq!(output.status.code(), Some(2));
    let stderr = output_stderr(&output);
    assert!(
        stderr.contains("compile error"),
        "existing compile error label must be preserved: {stderr}"
    );
    assert!(
        stderr.contains("source diagnostic:"),
        "text mode must emit diagnostic blocks: {stderr}"
    );
    Ok(())
}

#[test]
fn verify_text_malformed_yaml_emits_diagnostics() -> Result<(), Box<dyn std::error::Error>> {
    let dir = cli_tempdir()?;
    let workflow = dir.path().join("malformed.yaml");
    write_test_file(&workflow, MALFORMED_YAML.as_bytes())?;

    let output = run_cli(&[
        OsStr::new("verify"),
        OsStr::new("--profile"),
        OsStr::new("quick"),
        workflow.as_os_str(),
    ])?;
    assert_eq!(output.status.code(), Some(2));
    let stderr = output_stderr(&output);
    assert!(
        stderr.contains("YAML parse error"),
        "existing parse error label must be preserved: {stderr}"
    );
    assert!(
        stderr.contains("source diagnostic:"),
        "text mode must emit diagnostic blocks: {stderr}"
    );
    Ok(())
}

// ---------------------------------------------------------------------------
// Structured modes: envelope fields preserved, additive diagnostics array
// ---------------------------------------------------------------------------

#[test]
fn validate_yaml_envelope_preserved_with_diagnostics() -> Result<(), Box<dyn std::error::Error>>
{
    let dir = cli_tempdir()?;
    let workflow = dir.path().join("bad-ref.yaml");
    write_test_file(&workflow, UNDEFINED_REFERENCE_WORKFLOW.as_bytes())?;

    let output = run_cli(&[
        OsStr::new("validate"),
        workflow.as_os_str(),
        OsStr::new("--emit"),
        OsStr::new("yaml"),
    ])?;
    assert_eq!(output.status.code(), Some(2));
    assert_eq!(output_stdout(&output), "");
    let value = parse_yaml_stderr(&output_stderr(&output))?;
    assert_failure_envelope(&value, "ValidationFailed", 2, "compile error")?;
    Ok(())
}

#[test]
fn validate_postcard_envelope_preserved_with_diagnostics()
-> Result<(), Box<dyn std::error::Error>> {
    let dir = cli_tempdir()?;
    let workflow = dir.path().join("bad-ref.yaml");
    write_test_file(&workflow, UNDEFINED_REFERENCE_WORKFLOW.as_bytes())?;

    let output = run_cli(&[
        OsStr::new("validate"),
        workflow.as_os_str(),
        OsStr::new("--emit"),
        OsStr::new("postcard"),
    ])?;
    assert_eq!(output.status.code(), Some(2));
    assert_eq!(output_stdout(&output), "");
    let value = decode_postcard_stderr(&output.stderr)?;
    assert_failure_envelope(&value, "ValidationFailed", 2, "compile error")?;
    Ok(())
}

#[test]
fn run_yaml_envelope_preserved_with_diagnostics() -> Result<(), Box<dyn std::error::Error>> {
    let dir = cli_tempdir()?;
    let workflow = dir.path().join("bad-ref.yaml");
    write_test_file(&workflow, UNDEFINED_REFERENCE_WORKFLOW.as_bytes())?;
    let input_bin = dir.path().join("empty.bin");
    write_test_file(&input_bin, b"")?;

    let output = run_cli(&[
        OsStr::new("run"),
        workflow.as_os_str(),
        OsStr::new("--input-bin"),
        input_bin.as_os_str(),
        OsStr::new("--durability"),
        OsStr::new("none"),
        OsStr::new("--emit"),
        OsStr::new("yaml"),
    ])?;
    assert_eq!(output.status.code(), Some(3));
    let value = parse_yaml_stderr(&output_stderr(&output))?;
    assert_failure_envelope(&value, "CompileFailed", 3, "compile error")?;
    Ok(())
}

#[test]
fn verify_yaml_envelope_preserved_with_diagnostics() -> Result<(), Box<dyn std::error::Error>> {
    let dir = cli_tempdir()?;
    let workflow = dir.path().join("bad-ref.yaml");
    write_test_file(&workflow, UNDEFINED_REFERENCE_WORKFLOW.as_bytes())?;

    let output = run_cli(&[
        OsStr::new("verify"),
        OsStr::new("--profile"),
        OsStr::new("quick"),
        workflow.as_os_str(),
        OsStr::new("--emit"),
        OsStr::new("yaml"),
    ])?;
    assert_eq!(output.status.code(), Some(2));
    let value = parse_yaml_stderr(&output_stderr(&output))?;
    assert_failure_envelope(&value, "ValidationFailed", 2, "compilation failed")?;
    Ok(())
}

// ---------------------------------------------------------------------------
// Invariants: no diagnostics means no field; success paths untouched
// ---------------------------------------------------------------------------

#[test]
fn validate_yaml_envelope_unchanged_without_diagnostics()
-> Result<(), Box<dyn std::error::Error>> {
    let dir = cli_tempdir()?;
    let workflow = dir.path().join("utf16.yaml");
    // UTF-16 BOM: rejected before any source parse, so no diagnostics exist.
    write_test_file(&workflow, &[0xff, 0xfe, b'h', b'i'])?;

    let output = run_cli(&[
        OsStr::new("validate"),
        workflow.as_os_str(),
        OsStr::new("--emit"),
        OsStr::new("yaml"),
    ])?;
    assert_eq!(output.status.code(), Some(2));
    let value = parse_yaml_stderr(&output_stderr(&output))?;
    assert_eq!(require_str(&value, "error")?, "ValidationFailed");
    assert_eq!(require_u64(&value, "exit_code")?, 2);
    assert_eq!(
        value.get("success").and_then(|item| item.as_bool()),
        Some(false)
    );
    assert!(
        value.get("diagnostics").is_none(),
        "envelope must not gain a diagnostics field when no diagnostics exist"
    );
    Ok(())
}

#[test]
fn validate_success_path_unchanged() -> Result<(), Box<dyn std::error::Error>> {
    let dir = cli_tempdir()?;
    let workflow = dir.path().join("valid.yaml");
    write_test_file(&workflow, VALID_WORKFLOW.as_bytes())?;

    let output = run_cli(&[OsStr::new("validate"), workflow.as_os_str()])?;
    assert_eq!(output.status.code(), Some(0));
    assert_eq!(output_stdout(&output), "valid\n");
    assert_eq!(
        output_stderr(&output),
        "",
        "success path must not emit diagnostics"
    );
    Ok(())
}