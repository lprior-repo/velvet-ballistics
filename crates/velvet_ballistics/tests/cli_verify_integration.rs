#![forbid(unsafe_code)]

#[macro_use]
#[path = "support/test_assertions.rs"]
mod test_assertions;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

type Result<T = ()> = std::result::Result<T, Box<dyn std::error::Error>>;
const MINIMAL: &str = "valid/minimal.yaml";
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

fn fixture(name: &str) -> PathBuf {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name);
    assert!(path.is_file(), "missing fixture: {}", path.display());
    path
}

fn verify(path: &Path, profile: &str, flags: &[&str], code: i32) -> Result<Output> {
    let output = Command::new(env!("CARGO_BIN_EXE_velvet-ballistics"))
        .args(["verify", "--profile", profile])
        .args(flags)
        .arg(path)
        .output()?;
    check_assert_eq!(
        output.status.code(),
        Some(code),
        "verify {profile} {flags:?} {}: {}",
        path.display(),
        String::from_utf8_lossy(&output.stderr)
    );
    Ok(output)
}

fn report(profile: &str) -> Result<Value> {
    let output = verify(&fixture(MINIMAL), profile, &["--emit", "yaml"], 0)?;
    let doc: Value = serde_saphyr::from_str(std::str::from_utf8(&output.stdout)?)?;
    check_assert_eq!(doc.get("kind"), Some(&json!("verify_report")));
    check_assert_eq!(doc.get("success"), Some(&json!(true)));
    check_assert_eq!(doc.get("exit_code"), Some(&json!(0)));
    check_assert_eq!(doc.get("profile"), Some(&json!(profile)));
    Ok(doc)
}

fn check_formats(path: &Path, code: i32) -> Result {
    for flags in [
        &["--emit", "text"][..],
        &["--emit", "yaml"],
        &["--emit", "postcard"],
    ] {
        let output = verify(path, "quick", flags, code)?;
        if code == 0 {
            check_condition!(!output.stdout.is_empty(), "no output for {flags:?}");
        }
    }
    check_legacy_flags(path, "quick")
}

fn check_legacy_flags(path: &Path, profile: &str) -> Result {
    for flag in ["--json", "--jsonl"] {
        let output = verify(path, profile, &[flag], 2)?;
        check_condition!(output.stdout.is_empty(), "unexpected stdout for {flag}");
        check_assert_eq!(
            std::str::from_utf8(&output.stderr)?.lines().next(),
            Some(
                "invalid argument: --json and --jsonl are unsupported; use --emit text|yaml|postcard"
            ),
            "{profile} {flag}"
        );
    }
    Ok(())
}

fn check_invalid(path: &Path, profile: &str, reason: &str) -> Result {
    let output = verify(path, profile, &[], 2)?;
    let error = std::str::from_utf8(&output.stderr)?;
    check_condition!(error.contains("YAML parse error:"), "{error}");
    check_condition!(error.contains("source diagnostic:"), "{error}");
    check_condition!(error.contains(reason), "{error}");
    Ok(())
}

#[test]
fn bdd_happy_quick_profile_returns_ok_with_checks() -> Result {
    let output = verify(&fixture(MINIMAL), "quick", &[], 0)?;
    let text = std::str::from_utf8(&output.stdout)?;
    check_condition!(
        text.contains("passed: yaml_parse,compilation,ir_validation"),
        "{text}"
    );
    Ok(())
}

#[test]
fn bdd_format_parity_exit_code_identical_across_formats() -> Result {
    check_formats(&fixture(MINIMAL), 0)
}

#[test]
fn bdd_yaml_parse_error_returns_classified_error() -> Result {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("malformed.yaml");
    std::fs::write(&path, MALFORMED_YAML)?;
    check_invalid(&path, "quick", "Invalid YAML syntax")
}

#[test]
fn bdd_yaml_parse_exit_code_is_validation_failed() -> Result {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("invalid.yaml");
    std::fs::write(&path, "invalid: yaml: content: here:")?;
    check_invalid(&path, "quick", "Invalid YAML syntax")
}

#[test]
fn bdd_full_yaml_report_has_artifact_and_durability_evidence() -> Result {
    let doc = report("full")?;
    let digest = doc
        .get("digest")
        .and_then(Value::as_str)
        .ok_or("missing digest")?;
    check_assert_eq!(digest.len(), 64);
    check_condition!(digest.bytes().all(|byte| byte.is_ascii_hexdigit()));
    let artifact = doc.get("artifact").ok_or("missing artifact")?;
    for field in ["source_digest_hex", "ir_digest_hex"] {
        check_assert_eq!(artifact.get(field).and_then(Value::as_str), Some(digest));
    }
    check_assert_eq!(artifact.get("node_count"), Some(&json!(2)));
    check_assert_eq!(doc.pointer("/replay/replay_safe"), Some(&json!(false)));
    check_assert_eq!(doc.pointer("/replay/status"), Some(&json!("not_performed")));
    check_assert_eq!(doc.pointer("/durability/profile"), Some(&json!("none")));
    check_assert_eq!(
        doc.pointer("/durability/journal_written"),
        Some(&json!(false))
    );
    check_assert_eq!(doc.get("repair_hints"), Some(&json!([])));
    Ok(())
}

#[test]
fn explicit_yaml_success_is_nonempty_and_utf8_for_all_profiles() -> Result {
    for profile in ["quick", "standard", "full"] {
        let output = verify(&fixture(MINIMAL), profile, &["--emit", "yaml"], 0)?;
        check_condition!(!std::str::from_utf8(&output.stdout)?.trim().is_empty());
    }
    Ok(())
}

#[test]
fn both_legacy_json_flags_are_rejected_for_all_profiles() -> Result {
    for profile in ["quick", "standard", "full"] {
        check_legacy_flags(&fixture(MINIMAL), profile)?;
    }
    Ok(())
}

#[test]
fn bdd_full_profile_rejects_legacy_parallel() -> Result {
    check_invalid(
        &fixture("invalid/legacy_parallel.yaml"),
        "full",
        "legacy primitive not supported: parallel",
    )
}

#[test]
fn bdd_standard_profile_rejects_legacy_parallel() -> Result {
    check_invalid(
        &fixture("invalid/legacy_parallel.yaml"),
        "standard",
        "legacy primitive not supported: parallel",
    )
}

#[test]
fn bdd_inv001_exit_code_stable_across_formats_on_error() -> Result {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("bad.yaml");
    std::fs::write(&path, MALFORMED_YAML)?;
    check_formats(&path, 2)
}

#[test]
fn bdd_inv002_unknown_step_rejected_across_formats() -> Result {
    let path = fixture("invalid/unknown_step.yaml");
    check_invalid(&path, "quick", "unknown field: wizardry")?;
    check_formats(&path, 2)
}

#[test]
fn integration_verify_all_profiles_complete_without_panic() -> Result {
    for profile in ["quick", "standard", "full"] {
        let output = verify(&fixture(MINIMAL), profile, &[], 0)?;
        check_condition!(
            std::str::from_utf8(&output.stdout)?
                .lines()
                .any(|line| line == "verified")
        );
    }
    Ok(())
}

fn check_replay(profile: &str, expected: &[&str]) -> Result {
    let doc = report(profile)?;
    let sequence = json!(expected);
    check_assert_eq!(doc.get("checks"), Some(&sequence));
    check_assert_eq!(doc.pointer("/replay/replay_safe"), Some(&json!(false)));
    check_assert_eq!(doc.pointer("/replay/status"), Some(&json!("not_performed")));
    let output = verify(&fixture(MINIMAL), profile, &["--emit", "text"], 0)?;
    let text = std::str::from_utf8(&output.stdout)?;
    check_condition!(
        text.lines()
            .any(|line| line == format!("profile: {profile}"))
    );
    check_condition!(
        text.lines()
            .any(|line| line == format!("passed: {}", expected.join(",")))
    );
    check_condition!(text.lines().any(|line| line == "replay: not_performed"));
    check_assert_eq!(doc.pointer("/replay/gates_passed"), Some(&sequence));
    check_assert_eq!(doc.pointer("/replay/gate_sequence"), Some(&sequence));
    Ok(())
}

const BUDGET_GATES: &[&str] = &[
    "yaml_parse",
    "compilation",
    "ir_validation",
    "budget_computation",
    "boundedness_policy",
];

#[test]
fn integration_standard_profile_runs_ir_validation_gate() -> Result {
    check_replay("standard", BUDGET_GATES)
}

#[test]
fn integration_full_profile_runs_budget_gates() -> Result {
    check_replay("full", BUDGET_GATES)
}

#[test]
fn integration_quick_profile_skips_expensive_gates() -> Result {
    check_replay("quick", &["yaml_parse", "compilation", "ir_validation"])
}
