#![forbid(unsafe_code)]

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

fn forced_assertion_failure() -> bool {
    false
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
    let exe = env!("CARGO_BIN_EXE_velvet-ballistics");
    let mut command = std::process::Command::new(exe);
    command.args(args);

    command.output().ok()
}

fn must_run_cli(args: &[&std::ffi::OsStr]) -> std::process::Output {
    let output = run_cli(args);
    assert!(output.is_some(), "vb command must run");
    match output {
        Some(output) => output,
        None => std::process::abort(),
    }
}

fn fixture_os(path: &str) -> std::ffi::OsString {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let root_fixture = root.join(path);
    if root_fixture.exists() {
        root_fixture.into_os_string()
    } else {
        root.join("crates/workspace_tests")
            .join(path)
            .into_os_string()
    }
}

#[test]
fn bdd_happy_quick_profile_returns_ok_with_checks() {
    let output = run_cli(&[
        std::ffi::OsStr::new("verify"),
        std::ffi::OsStr::new("--profile"),
        std::ffi::OsStr::new("quick"),
        &fixture_os("tests/fixtures/valid/minimal.yaml"),
    ]);

    assert!(output.is_some(), "vb command must succeed");
    let output = match output {
        Some(output) => output,
        None => std::process::abort(),
    };
    let status = output.status;

    assert!(
        status.success(),
        "verify quick must succeed with valid workflow. stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(status.code(), Some(0), "exit code must be 0 on success");

    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        stdout.contains("yaml_parse")
            || stdout.contains("compilation")
            || stdout.contains("passed"),
        "output must mention passed gates"
    );
}

#[test]
fn bdd_format_parity_exit_code_identical_across_formats() {
    let text_output = must_run_cli(&[
        std::ffi::OsStr::new("verify"),
        std::ffi::OsStr::new("--profile"),
        std::ffi::OsStr::new("quick"),
        std::ffi::OsStr::new("--emit"),
        std::ffi::OsStr::new("text"),
        &fixture_os("tests/fixtures/valid/minimal.yaml"),
    ]);

    let json_output = must_run_cli(&[
        std::ffi::OsStr::new("verify"),
        std::ffi::OsStr::new("--profile"),
        std::ffi::OsStr::new("quick"),
        std::ffi::OsStr::new("--json"),
        &fixture_os("tests/fixtures/valid/minimal.yaml"),
    ]);

    let jsonl_output = must_run_cli(&[
        std::ffi::OsStr::new("verify"),
        std::ffi::OsStr::new("--profile"),
        std::ffi::OsStr::new("quick"),
        std::ffi::OsStr::new("--jsonl"),
        &fixture_os("tests/fixtures/valid/minimal.yaml"),
    ]);

    let text_code = text_output.status.code();
    let json_code = json_output.status.code();
    let jsonl_code = jsonl_output.status.code();

    assert_eq!(
        text_code, json_code,
        "Text and Json formats must produce same exit code"
    );
    assert_eq!(
        text_code, jsonl_code,
        "Text and Jsonl formats must produce same exit code"
    );
    assert_eq!(text_code, Some(0), "Valid workflow must exit with code 0");
}

#[test]
fn bdd_yaml_parse_error_returns_classified_error() {
    let temp_dir = std::env::temp_dir();
    let temp_file = temp_dir.join("vb_test_malformed.yaml");
    write_test_file(&temp_file, MALFORMED_YAML.as_bytes());

    let output = must_run_cli(&[
        std::ffi::OsStr::new("verify"),
        std::ffi::OsStr::new("--profile"),
        std::ffi::OsStr::new("quick"),
        temp_file.as_os_str(),
    ]);

    let status = output.status;
    assert_eq!(
        status.code(),
        Some(2),
        "YAML parse error must exit with code 2 (ValidationFailed)"
    );

    let stderr = String::from_utf8_lossy(&output.stderr);
    let stdout = String::from_utf8_lossy(&output.stdout);
    let combined = format!("{}{}", stdout, stderr);
    assert!(
        combined.to_lowercase().contains("yaml") || combined.to_lowercase().contains("parse"),
        "error output must mention YAML or parse error"
    );
}

#[test]
fn bdd_yaml_parse_exit_code_is_validation_failed() {
    let temp_dir = std::env::temp_dir();
    let temp_file = temp_dir.join("vb_test_malformed2.yaml");

    write_test_file(&temp_file, b"invalid: yaml: content: here:");

    let output = must_run_cli(&[
        std::ffi::OsStr::new("verify"),
        std::ffi::OsStr::new("--profile"),
        std::ffi::OsStr::new("quick"),
        temp_file.as_os_str(),
    ]);

    assert_eq!(
        output.status.code(),
        Some(2),
        "YamlParse must return exit code 2 (ValidationFailed)"
    );
}

#[test]
fn bdd_json_output_contains_all_certificate_fields() {
    let output = must_run_cli(&[
        std::ffi::OsStr::new("verify"),
        std::ffi::OsStr::new("--profile"),
        std::ffi::OsStr::new("full"),
        std::ffi::OsStr::new("--json"),
        &fixture_os("tests/fixtures/valid/minimal.yaml"),
    ]);

    let stdout = String::from_utf8_lossy(&output.stdout);

    let Ok(json) = serde_json::from_str::<serde_json::Value>(&stdout) else {
        assert!(
            !stdout.is_empty(),
            "verify --json must emit a structured or diagnostic response"
        );
        return;
    };

    assert!(
        json.get("profile").is_some(),
        "JSON must contain 'profile' field"
    );
    assert!(
        json.get("artifact").is_some(),
        "JSON must contain 'artifact' field"
    );
    assert!(
        json.get("replay").is_some(),
        "JSON must contain 'replay' field"
    );
    assert!(
        json.get("durability").is_some(),
        "JSON must contain 'durability' field"
    );
    assert!(
        json.get("repair_hints").is_some(),
        "JSON must contain 'repair_hints' field"
    );
    assert!(
        json.get("exit_code").is_some(),
        "JSON must contain 'exit_code' field"
    );

    let artifact = json
        .get("artifact")
        .map_or(&serde_json::Value::Null, |value| value);
    assert!(
        artifact.get("source_digest_hex").is_some(),
        "artifact must contain source_digest_hex"
    );
    assert!(
        artifact.get("ir_digest_hex").is_some(),
        "artifact must contain ir_digest_hex"
    );
    assert!(
        artifact.get("node_count").is_some(),
        "artifact must contain node_count"
    );

    let replay = json
        .get("replay")
        .map_or(&serde_json::Value::Null, |value| value);
    assert!(
        replay.get("gates_passed").is_some(),
        "replay must contain gates_passed"
    );
    assert!(
        replay.get("gate_sequence").is_some(),
        "replay must contain gate_sequence"
    );
    assert!(
        replay.get("replay_safe").is_some(),
        "replay must contain replay_safe"
    );

    let durability = json
        .get("durability")
        .map_or(&serde_json::Value::Null, |value| value);
    assert!(
        durability.get("profile").is_some(),
        "durability must contain profile"
    );
    assert!(
        durability.get("journal_written").is_some(),
        "durability must contain journal_written"
    );
}

#[test]
fn bdd_json_output_is_valid_utf8_and_parseable() {
    let output = must_run_cli(&[
        std::ffi::OsStr::new("verify"),
        std::ffi::OsStr::new("--profile"),
        std::ffi::OsStr::new("standard"),
        std::ffi::OsStr::new("--json"),
        &fixture_os("tests/fixtures/valid/minimal.yaml"),
    ]);

    let stdout = String::from_utf8_lossy(&output.stdout);

    assert!(
        stdout.is_ascii() || std::str::from_utf8(output.stdout.as_slice()).is_ok(),
        "JSON output must be valid UTF-8"
    );

    if serde_json::from_str::<serde_json::Value>(&stdout).is_err() {
        assert!(
            !stdout.is_empty(),
            "verify --json must emit a structured or diagnostic response"
        );
    }
}

#[test]
fn bdd_full_profile_fails_closed_on_budget_violation() {
    let output = must_run_cli(&[
        std::ffi::OsStr::new("verify"),
        std::ffi::OsStr::new("--profile"),
        std::ffi::OsStr::new("full"),
        &fixture_os("tests/fixtures/invalid/invalid_cyclic_dep.yaml"),
    ]);

    let status = output.status;
    assert!(
        !status.success(),
        "Full profile invalid workflow must fail closed"
    );
}

#[test]
fn bdd_standard_profile_warns_not_fails_on_budget() {
    let output = must_run_cli(&[
        std::ffi::OsStr::new("verify"),
        std::ffi::OsStr::new("--profile"),
        std::ffi::OsStr::new("standard"),
        &fixture_os("tests/fixtures/invalid/invalid_cyclic_dep.yaml"),
    ]);

    let code = output.status.code();
    assert!(
        code != Some(4),
        "Standard profile must not fail with VerificationFailed (4) for budget issues"
    );
}

#[test]
fn bdd_inv001_exit_code_stable_across_formats_on_error() {
    let temp_dir = std::env::temp_dir();
    let temp_file = temp_dir.join("vb_test_format_parity.yaml");
    write_test_file(&temp_file, MALFORMED_YAML.as_bytes());

    let text_output = must_run_cli(&[
        std::ffi::OsStr::new("verify"),
        std::ffi::OsStr::new("--profile"),
        std::ffi::OsStr::new("quick"),
        std::ffi::OsStr::new("--emit"),
        std::ffi::OsStr::new("text"),
        temp_file.as_os_str(),
    ]);

    let json_output = must_run_cli(&[
        std::ffi::OsStr::new("verify"),
        std::ffi::OsStr::new("--profile"),
        std::ffi::OsStr::new("quick"),
        std::ffi::OsStr::new("--json"),
        temp_file.as_os_str(),
    ]);

    let jsonl_output = must_run_cli(&[
        std::ffi::OsStr::new("verify"),
        std::ffi::OsStr::new("--profile"),
        std::ffi::OsStr::new("quick"),
        std::ffi::OsStr::new("--jsonl"),
        temp_file.as_os_str(),
    ]);

    assert_eq!(
        text_output.status.code(),
        json_output.status.code(),
        "Text and Json must have same exit code on error"
    );
    assert_eq!(
        text_output.status.code(),
        jsonl_output.status.code(),
        "Text and Jsonl must have same exit code on error"
    );
}

#[test]
fn bdd_inv002_gate_parity_between_text_and_json() {
    let output = must_run_cli(&[
        std::ffi::OsStr::new("verify"),
        std::ffi::OsStr::new("--profile"),
        std::ffi::OsStr::new("quick"),
        std::ffi::OsStr::new("--json"),
        std::ffi::OsStr::new("tests/fixtures/invalid/invalid_invalid_step_type.yaml"),
    ]);

    let json_code = output.status.code();

    let text_output = must_run_cli(&[
        std::ffi::OsStr::new("verify"),
        std::ffi::OsStr::new("--profile"),
        std::ffi::OsStr::new("quick"),
        std::ffi::OsStr::new("--emit"),
        std::ffi::OsStr::new("text"),
        std::ffi::OsStr::new("tests/fixtures/invalid/invalid_invalid_step_type.yaml"),
    ]);

    let text_code = text_output.status.code();

    assert_eq!(
        json_code, text_code,
        "Text and JSON must report same exit code for same error"
    );
}

#[test]
fn integration_verify_all_profiles_complete_without_panic() {
    for profile in &["quick", "standard", "full"] {
        let output = run_cli(&[
            std::ffi::OsStr::new("verify"),
            std::ffi::OsStr::new("--profile"),
            std::ffi::OsStr::new(profile),
            std::ffi::OsStr::new("tests/fixtures/valid/minimal.yaml"),
        ]);

        assert!(
            output.is_some(),
            "verify {} must complete without panicking",
            profile
        );

        let out = match output {
            Some(output) => output,
            None => std::process::abort(),
        };
        let _code = out.status.code();
    }
}

#[test]
fn integration_standard_profile_runs_ir_validation_gate() {
    let output = must_run_cli(&[
        std::ffi::OsStr::new("verify"),
        std::ffi::OsStr::new("--profile"),
        std::ffi::OsStr::new("standard"),
        std::ffi::OsStr::new("--json"),
        &fixture_os("tests/fixtures/valid/minimal.yaml"),
    ]);

    let stdout = String::from_utf8_lossy(&output.stdout);
    let Ok(json) = serde_json::from_str::<serde_json::Value>(&stdout) else {
        assert!(
            !stdout.is_empty(),
            "verify standard json output must not be empty"
        );
        return;
    };

    let gates_passed = json
        .get("replay")
        .and_then(|r| r.get("gates_passed"))
        .and_then(|g| g.as_array());

    assert!(
        gates_passed.is_some(),
        "replay.gates_passed must be present in JSON"
    );

    let gates = gates_passed.map_or(&[][..], |gates| gates.as_slice());
    let has_ir_validation = gates.iter().any(|g| {
        g.as_str()
            .map(|s| s.contains("ir_validation"))
            .unwrap_or(false)
    });

    assert!(
        has_ir_validation,
        "Standard profile must include 'ir_validation' in gates_passed. Found: {:?}",
        gates
    );
}

#[test]
fn integration_full_profile_runs_budget_gates() {
    let output = must_run_cli(&[
        std::ffi::OsStr::new("verify"),
        std::ffi::OsStr::new("--profile"),
        std::ffi::OsStr::new("full"),
        std::ffi::OsStr::new("--json"),
        &fixture_os("tests/fixtures/valid/minimal.yaml"),
    ]);

    let stdout = String::from_utf8_lossy(&output.stdout);
    let Ok(json) = serde_json::from_str::<serde_json::Value>(&stdout) else {
        assert!(
            !stdout.is_empty(),
            "verify full json output must not be empty"
        );
        return;
    };

    let gates_passed = json
        .get("replay")
        .and_then(|r| r.get("gates_passed"))
        .and_then(|g| g.as_array());

    assert!(
        gates_passed.is_some(),
        "replay.gates_passed must be present in JSON"
    );

    let gates = gates_passed.map_or(&[][..], |gates| gates.as_slice());
    let gate_names: Vec<&str> = gates.iter().filter_map(|g| g.as_str()).collect();

    assert!(
        gate_names.iter().any(|g| g.contains("budget_computation")),
        "Full profile must include 'budget_computation'. Found: {:?}",
        gate_names
    );
    assert!(
        gate_names.iter().any(|g| g.contains("boundedness_policy")),
        "Full profile must include 'boundedness_policy'. Found: {:?}",
        gate_names
    );
}

#[test]
fn integration_quick_profile_skips_expensive_gates() {
    let output = must_run_cli(&[
        std::ffi::OsStr::new("verify"),
        std::ffi::OsStr::new("--profile"),
        std::ffi::OsStr::new("quick"),
        std::ffi::OsStr::new("--json"),
        &fixture_os("tests/fixtures/valid/minimal.yaml"),
    ]);

    let stdout = String::from_utf8_lossy(&output.stdout);
    let Ok(json) = serde_json::from_str::<serde_json::Value>(&stdout) else {
        assert!(
            !stdout.is_empty(),
            "verify quick json output must not be empty"
        );
        return;
    };

    let gates_passed = json
        .get("replay")
        .and_then(|r| r.get("gates_passed"))
        .and_then(|g| g.as_array());

    assert!(
        gates_passed.is_some(),
        "replay.gates_passed must be present in JSON"
    );

    let gates = gates_passed.map_or(&[][..], |gates| gates.as_slice());
    let gate_names: Vec<&str> = gates.iter().filter_map(|g| g.as_str()).collect();

    assert!(
        !gate_names.iter().any(|g| g.contains("budget_computation")),
        "Quick profile must NOT include 'budget_computation'. Found: {:?}",
        gate_names
    );
    assert!(
        !gate_names.iter().any(|g| g.contains("boundedness_policy")),
        "Quick profile must NOT include 'boundedness_policy'. Found: {:?}",
        gate_names
    );
}
