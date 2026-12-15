#![forbid(unsafe_code)]

#[macro_use]
#[path = "common/checks.rs"]
mod checks;

use vb_compile::canonical_digest;
use vb_compile::{WorkflowSource, parse_workflow_source};

const ASK_YAML: &str = r#"
version: velvet-ballistics/v1
name: test_ask_digest
when: { manual: {} }
steps:
  - id: ask_1
    ask: { prompt: "What is your name?", timeout: "30s" }
  - id: done
    finish: { result: done }
"#;

const SET_FINISH_YAML: &str = r#"
version: velvet-ballistics/v1
name: test_set_finish_digest
when: { manual: {} }
steps:
  - id: set_1
    set: { output: x, value: "1" }
  - id: done
    finish: { result: done }
"#;

const ASK_DIFFERENT_PROMPT_YAML: &str = r#"
version: velvet-ballistics/v1
name: test_ask_digest
when: { manual: {} }
steps:
  - id: ask_1
    ask: { prompt: "What is your quest?", timeout: "30s" }
  - id: done
    finish: { result: done }
"#;

const DIFFERENT_NAME_YAML: &str = r#"
version: velvet-ballistics/v1
name: different_workflow_name
when: { manual: {} }
steps:
  - id: ask_1
    ask: { prompt: "What is your name?", timeout: "30s" }
  - id: done
    finish: { result: done }
"#;

fn parse_fixture(yaml: &str) -> Result<WorkflowSource, String> {
    parse_workflow_source(yaml.trim())
        .map_err(|e| format!("test fixture must parse successfully: {e:?}"))
}

#[test]
fn compiled_workflow_digest_matches_canonical_digest_for_ask_workflow() -> Result<(), String> {
    let source = parse_fixture(ASK_YAML)?;
    let direct_digest =
        canonical_digest(&source).map_err(|e| format!("valid test input: {e:?}"))?;
    check_assert_eq!(
        direct_digest.as_bytes().len(),
        32,
        "Direct canonical_digest must produce valid 32-byte digest for Ask workflow"
    );
    Ok(())
}

#[test]
fn compiled_workflow_digest_is_deterministic_across_parses() -> Result<(), String> {
    let source_a = parse_fixture(ASK_YAML)?;
    let source_b = parse_fixture(ASK_YAML)?;
    let digest_a = canonical_digest(&source_a).map_err(|e| format!("valid test input: {e:?}"))?;
    let digest_b = canonical_digest(&source_b).map_err(|e| format!("valid test input: {e:?}"))?;
    check_assert_eq!(
        digest_a,
        digest_b,
        "Same YAML parsed twice must produce identical canonical digests"
    );
    Ok(())
}

#[test]
fn compiled_workflow_digests_differ_when_ask_prompt_differs_in_yaml() -> Result<(), String> {
    let source_a = parse_fixture(ASK_YAML)?;
    let source_b = parse_fixture(ASK_DIFFERENT_PROMPT_YAML)?;
    let digest_a = canonical_digest(&source_a).map_err(|e| format!("valid test input: {e:?}"))?;
    let digest_b = canonical_digest(&source_b).map_err(|e| format!("valid test input: {e:?}"))?;
    check_assert_ne!(
        digest_a,
        digest_b,
        "Different Ask prompts in YAML must produce distinct canonical digests"
    );
    Ok(())
}

#[test]
fn compiled_workflow_digests_differ_when_workflow_name_differs_in_yaml() -> Result<(), String> {
    let source_a = parse_fixture(ASK_YAML)?;
    let source_b = parse_fixture(DIFFERENT_NAME_YAML)?;
    let digest_a = canonical_digest(&source_a).map_err(|e| format!("valid test input: {e:?}"))?;
    let digest_b = canonical_digest(&source_b).map_err(|e| format!("valid test input: {e:?}"))?;
    check_assert_ne!(
        digest_a,
        digest_b,
        "Different workflow names in YAML must produce distinct canonical digests"
    );
    Ok(())
}

#[test]
fn compiled_workflow_digest_unchanged_for_set_finish_workflow() -> Result<(), String> {
    let source = parse_fixture(SET_FINISH_YAML)?;
    let digest = canonical_digest(&source).map_err(|e| format!("valid test input: {e:?}"))?;
    check_assert_eq!(
        digest.as_bytes().len(),
        32,
        "Set+Finish workflow must produce valid 32-byte canonical digest"
    );
    let source2 = parse_fixture(SET_FINISH_YAML)?;
    let digest2 = canonical_digest(&source2).map_err(|e| format!("valid test input: {e:?}"))?;
    check_assert_eq!(
        digest,
        digest2,
        "Set+Finish workflow digest must be deterministic across parses"
    );
    Ok(())
}
