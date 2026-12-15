#![forbid(unsafe_code)]

#[macro_use]
#[path = "common/checks.rs"]
mod checks;

use vb_compile::canonical_digest;
use vb_compile::parse_workflow_source;

#[test]
fn yaml_with_ask_and_timeout_produces_semantic_digest_changing_timeout() -> Result<(), String> {
    let yaml_10s = r#"
version: velvet-ballistics/v1
name: e2e_timeout_test
when: { manual: {} }
steps:
  - id: ask_1
    ask: { prompt: "What is your name?", timeout: "10s" }
  - id: done
    finish: { result: done }
"#;
    let yaml_60s = r#"
version: velvet-ballistics/v1
name: e2e_timeout_test
when: { manual: {} }
steps:
  - id: ask_1
    ask: { prompt: "What is your name?", timeout: "60s" }
  - id: done
    finish: { result: done }
"#;
    let s10 = parse_workflow_source(yaml_10s.trim()).map_err(|e| format!("parse: {e:?}"))?;
    let s60 = parse_workflow_source(yaml_60s.trim()).map_err(|e| format!("parse: {e:?}"))?;
    let digest_10s = canonical_digest(&s10).map_err(|e| format!("valid test input: {e:?}"))?;
    let digest_60s = canonical_digest(&s60).map_err(|e| format!("valid test input: {e:?}"))?;
    check_assert_ne!(
        digest_10s,
        digest_60s,
        "E2E: different Ask timeouts must produce distinct canonical digests"
    );
    Ok(())
}

#[test]
fn yaml_with_ask_and_timeout_none_vs_some_produces_distinct_digests() -> Result<(), String> {
    let yaml_no_timeout = r#"
version: velvet-ballistics/v1
name: e2e_timeout_none_test
when: { manual: {} }
steps:
  - id: ask_1
    ask: { prompt: "What is your name?" }
  - id: done
    finish: { result: done }
"#;
    let yaml_with_timeout = r#"
version: velvet-ballistics/v1
name: e2e_timeout_none_test
when: { manual: {} }
steps:
  - id: ask_1
    ask: { prompt: "What is your name?", timeout: "30s" }
  - id: done
    finish: { result: done }
"#;
    let s1 = parse_workflow_source(yaml_no_timeout.trim()).map_err(|e| format!("parse: {e:?}"))?;
    let s2 =
        parse_workflow_source(yaml_with_timeout.trim()).map_err(|e| format!("parse: {e:?}"))?;
    let digest_no_timeout =
        canonical_digest(&s1).map_err(|e| format!("valid test input: {e:?}"))?;
    let digest_with_timeout =
        canonical_digest(&s2).map_err(|e| format!("valid test input: {e:?}"))?;
    check_assert_ne!(
        digest_no_timeout,
        digest_with_timeout,
        "E2E: Ask with no timeout vs with timeout must produce distinct digests"
    );
    Ok(())
}

#[test]
fn yaml_with_ask_single_char_prompt_produces_valid_digest() -> Result<(), String> {
    let yaml = r#"
version: velvet-ballistics/v1
name: e2e_minimal_prompt_test
when: { manual: {} }
steps:
  - id: ask_1
    ask: { prompt: "x", timeout: "30s" }
  - id: done
    finish: { result: done }
"#;
    let source = parse_workflow_source(yaml.trim()).map_err(|e| format!("parse: {e:?}"))?;
    let digest = canonical_digest(&source).map_err(|e| format!("valid test input: {e:?}"))?;
    check_assert_eq!(
        digest.as_bytes().len(),
        32,
        "E2E: single-char prompt must produce valid 32-byte digest"
    );
    Ok(())
}

#[test]
fn yaml_with_ask_prompt_changes_produce_distinct_digests() -> Result<(), String> {
    let yaml_a = r#"
version: velvet-ballistics/v1
name: e2e_prompt_test
when: { manual: {} }
steps:
  - id: ask_1
    ask: { prompt: "alpha" }
  - id: done
    finish: { result: done }
"#;
    let yaml_b = r#"
version: velvet-ballistics/v1
name: e2e_prompt_test
when: { manual: {} }
steps:
  - id: ask_1
    ask: { prompt: "beta" }
  - id: done
    finish: { result: done }
"#;
    let s1 = parse_workflow_source(yaml_a.trim()).map_err(|e| format!("parse: {e:?}"))?;
    let s2 = parse_workflow_source(yaml_b.trim()).map_err(|e| format!("parse: {e:?}"))?;
    let digest_a = canonical_digest(&s1).map_err(|e| format!("valid test input: {e:?}"))?;
    let digest_b = canonical_digest(&s2).map_err(|e| format!("valid test input: {e:?}"))?;
    check_assert_ne!(
        digest_a,
        digest_b,
        "E2E: different Ask prompts must produce distinct digests"
    );
    Ok(())
}

#[test]
fn yaml_with_set_finish_produces_deterministic_digest_unaffected_by_ask_fix() -> Result<(), String>
{
    let yaml = r#"
version: velvet-ballistics/v1
name: e2e_set_finish_test
when: { manual: {} }
steps:
  - id: set_1
    set: { output: result, value: "42" }
  - id: done
    finish: { result: done }
"#;
    let s1 = parse_workflow_source(yaml.trim()).map_err(|e| format!("parse: {e:?}"))?;
    let s2 = parse_workflow_source(yaml.trim()).map_err(|e| format!("parse: {e:?}"))?;
    let digest_a = canonical_digest(&s1).map_err(|e| format!("valid test input: {e:?}"))?;
    let digest_b = canonical_digest(&s2).map_err(|e| format!("valid test input: {e:?}"))?;
    check_assert_eq!(
        digest_a,
        digest_b,
        "E2E: Set+Finish workflow digest must be deterministic"
    );
    check_assert_eq!(
        digest_a.as_bytes().len(),
        32,
        "E2E: Set+Finish workflow must produce valid 32-byte digest"
    );
    Ok(())
}

#[test]
fn yaml_with_multi_step_ask_workflow_produces_deterministic_digest() -> Result<(), String> {
    let yaml = r#"
version: velvet-ballistics/v1
name: e2e_multi_step
when: { manual: {} }
steps:
  - id: set_name
    set: { output: name, value: "Alice" }
  - id: ask_continue
    ask: { prompt: "Continue?", timeout: "120s" }
  - id: done
    finish: { result: done }
"#;
    let s1 = parse_workflow_source(yaml.trim()).map_err(|e| format!("parse: {e:?}"))?;
    let s2 = parse_workflow_source(yaml.trim()).map_err(|e| format!("parse: {e:?}"))?;
    let digest_a = canonical_digest(&s1).map_err(|e| format!("valid test input: {e:?}"))?;
    let digest_b = canonical_digest(&s2).map_err(|e| format!("valid test input: {e:?}"))?;
    check_assert_eq!(
        digest_a,
        digest_b,
        "E2E: multi-step Ask workflow digest must be deterministic"
    );
    Ok(())
}

#[test]
fn yaml_same_content_different_layout_produces_identical_digest() -> Result<(), String> {
    let yaml_compact = r#"version: velvet-ballistics/v1
name: e2e_format_test
when: { manual: {} }
steps:
  - id: ask_1
    ask: { prompt: "hello", timeout: "30s" }
  - id: done
    finish: { result: done }"#;

    let yaml_spacious = r#"

version: velvet-ballistics/v1
name: e2e_format_test
when: { manual: {} }
steps:
  - id: ask_1
    ask: { prompt: "hello", timeout: "30s" }
  - id: done
    finish: { result: done }

"#;
    let s1 = parse_workflow_source(yaml_compact.trim()).map_err(|e| format!("parse: {e:?}"))?;
    let s2 = parse_workflow_source(yaml_spacious.trim()).map_err(|e| format!("parse: {e:?}"))?;
    let digest_compact = canonical_digest(&s1).map_err(|e| format!("valid test input: {e:?}"))?;
    let digest_spacious = canonical_digest(&s2).map_err(|e| format!("valid test input: {e:?}"))?;
    check_assert_eq!(
        digest_compact,
        digest_spacious,
        "E2E: YAML formatting differences must not affect canonical digest"
    );
    Ok(())
}
