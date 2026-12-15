#![forbid(unsafe_code)]

#[macro_use]
#[path = "common/checks.rs"]
mod checks;

mod common;
use common::{
    ask_source, empty_source, finish_source_integer, finish_source_string, set_finish_source,
    set_source,
};
use vb_compile::StepPrimitive;
use vb_compile::canonical_digest;

#[test]
fn digest_step_primitive_ask_produces_different_result_than_catch_all_would() -> Result<(), String>
{
    let _ask_source = ask_source("hello", Some("30s"));

    let source_a = ask_source("hello", None);
    let source_b = ask_source("world", None);

    let digest_a = canonical_digest(&source_a).map_err(|e| format!("valid test input: {e:?}"))?;
    let digest_b = canonical_digest(&source_b).map_err(|e| format!("valid test input: {e:?}"))?;

    check_assert_ne!(
        digest_a,
        digest_b,
        "TC-001: Ask must use explicit arm that hashes prompt — different prompts must yield different digests"
    );
    Ok(())
}

#[test]
fn digest_step_primitive_ask_hashes_prompt_proving_explicit_arm() -> Result<(), String> {
    let source_a = ask_source("short_prompt", Some("30s"));
    let source_b = ask_source("a_different_prompt", Some("30s"));

    let digest_a = canonical_digest(&source_a).map_err(|e| format!("valid test input: {e:?}"))?;
    let digest_b = canonical_digest(&source_b).map_err(|e| format!("valid test input: {e:?}"))?;

    check_assert_ne!(
        digest_a,
        digest_b,
        "TC-001: prompt content must affect digest (explicit arm), not catch-all which ignores prompt"
    );
    Ok(())
}

#[test]
fn digest_step_primitive_accepts_empty_prompt_without_panic_none_timeout() -> Result<(), String> {
    let source = ask_source("", None);
    let digest = canonical_digest(&source).map_err(|e| format!("valid test input: {e:?}"))?;
    check_assert_eq!(
        digest.as_bytes().len(),
        32,
        "TC-003: empty prompt with None timeout must produce valid 32-byte digest"
    );
    Ok(())
}

#[test]
fn digest_step_primitive_accepts_empty_prompt_without_panic_some_empty_timeout()
-> Result<(), String> {
    let source = ask_source("", Some(""));
    let digest = canonical_digest(&source).map_err(|e| format!("valid test input: {e:?}"))?;
    check_assert_eq!(
        digest.as_bytes().len(),
        32,
        "TC-003: empty prompt with Some(\"\") timeout must produce valid 32-byte digest"
    );
    Ok(())
}

#[test]
fn digest_step_primitive_accepts_empty_prompt_without_panic_some_nonempty_timeout()
-> Result<(), String> {
    let source = ask_source("", Some("30s"));
    let digest = canonical_digest(&source).map_err(|e| format!("valid test input: {e:?}"))?;
    check_assert_eq!(
        digest.as_bytes().len(),
        32,
        "TC-003: empty prompt with Some(30s) timeout must produce valid 32-byte digest"
    );
    Ok(())
}

#[test]
fn digest_step_primitive_uses_distinct_sentinel_for_none_timeout() -> Result<(), String> {
    let source_none = ask_source("prompt", None);
    let source_some_empty = ask_source("prompt", Some(""));

    let digest_none =
        canonical_digest(&source_none).map_err(|e| format!("valid test input: {e:?}"))?;
    let digest_some_empty =
        canonical_digest(&source_some_empty).map_err(|e| format!("valid test input: {e:?}"))?;

    check_assert_ne!(
        digest_none,
        digest_some_empty,
        "TC-004: None timeout sentinel (b\"no_timeout\") must differ from Some(\"\") (b\"timeout\" + b\"\")"
    );
    Ok(())
}

#[test]
fn digest_step_primitive_does_not_panic_for_ask_normal_variant() -> Result<(), String> {
    let source = ask_source("hello", Some("30s"));
    let _ = canonical_digest(&source).map_err(|e| format!("valid test input: {e:?}"))?;
    Ok(())
}

#[test]
fn digest_step_primitive_does_not_panic_for_ask_empty_prompt_none_timeout() -> Result<(), String> {
    let source = ask_source("", None);
    let _ = canonical_digest(&source).map_err(|e| format!("valid test input: {e:?}"))?;
    Ok(())
}

#[test]
fn digest_step_primitive_does_not_panic_for_ask_large_prompt() -> Result<(), String> {
    let large_prompt = "a".repeat(10240);
    let source = ask_source(&large_prompt, None);
    let _ = canonical_digest(&source).map_err(|e| format!("valid test input: {e:?}"))?;
    Ok(())
}

#[test]
fn digest_step_primitive_does_not_panic_for_ask_prompt_with_all_visible_controls()
-> Result<(), String> {
    let prompt: String = (0u8..=127).map(char::from).collect();
    let source = ask_source(&prompt, None);
    let _ = canonical_digest(&source).map_err(|e| format!("valid test input: {e:?}"))?;
    Ok(())
}

#[test]
fn digest_step_primitive_does_not_panic_for_set_primitive() -> Result<(), String> {
    let source = set_source("x", "1");
    let _ = canonical_digest(&source).map_err(|e| format!("valid test input: {e:?}"))?;
    Ok(())
}

#[test]
fn digest_step_primitive_does_not_panic_for_finish_string_primitive() -> Result<(), String> {
    let source = finish_source_string("done");
    let _ = canonical_digest(&source).map_err(|e| format!("valid test input: {e:?}"))?;
    Ok(())
}

#[test]
fn digest_step_primitive_does_not_panic_for_finish_integer_primitive() -> Result<(), String> {
    let source = finish_source_integer(42);
    let _ = canonical_digest(&source).map_err(|e| format!("valid test input: {e:?}"))?;
    Ok(())
}

#[test]
fn digest_step_primitive_does_not_panic_for_empty_source() -> Result<(), String> {
    let source = empty_source();
    let _ = canonical_digest(&source).map_err(|e| format!("valid test input: {e:?}"))?;
    Ok(())
}

#[test]
fn digest_step_primitive_does_not_panic_for_do_primitive_catch_all() -> Result<(), String> {
    use vb_compile::{StepAst, TriggerAst, WorkflowSource};
    use vb_yaml::yaml_ast::types::WorkflowSourceParts;
    let source = WorkflowSource::new(WorkflowSourceParts {
        version: "velvet-ballistics/v1".to_string(),
        name: "test_do".to_string(),
        trigger: TriggerAst::Manual,
        inputs: vec![],
        vars: vec![],
        secrets: vec![],
        steps: vec![StepAst {
            id: "do_1".to_string(),
            name: None,
            condition: None,
            primitive: StepPrimitive::Do {
                action: "test_action".to_string(),
                input: "test_input".to_string(),
            },
            with: None,
            retry: None,
            on_error: None,
            then: None,
        }],
        result: None,
        examples: vec![],
    });
    let _ = canonical_digest(&source).map_err(|e| format!("valid test input: {e:?}"))?;
    Ok(())
}

#[test]
fn canonical_digest_does_not_panic_for_ask_with_empty_timeout() -> Result<(), String> {
    let source = ask_source("hello", Some(""));
    let _ = canonical_digest(&source).map_err(|e| format!("valid test input: {e:?}"))?;
    Ok(())
}

#[test]
fn canonical_digest_does_not_panic_for_set_finish_source() -> Result<(), String> {
    let source = set_finish_source();
    let _ = canonical_digest(&source).map_err(|e| format!("valid test input: {e:?}"))?;
    Ok(())
}
