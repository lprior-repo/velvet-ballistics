#![forbid(unsafe_code)]

#[macro_use]
#[path = "common/checks.rs"]
mod checks;

mod common;
use common::{finish_source_integer, finish_source_string, set_finish_source, set_source};
use vb_compile::canonical_digest;

#[test]
fn canonical_digest_produces_valid_digest_for_set_only_source() -> Result<(), String> {
    let source = set_source("x", "1");
    let digest = canonical_digest(&source).map_err(|e| format!("valid test input: {e:?}"))?;
    check_assert_eq!(
        digest.as_bytes().len(),
        32,
        "INV-ASK-007: Set-only source must produce valid 32-byte digest"
    );
    Ok(())
}

#[test]
fn canonical_digest_is_deterministic_for_set_only_source() -> Result<(), String> {
    let source = set_source("x", "1");
    let digest_a = canonical_digest(&source).map_err(|e| format!("valid test input: {e:?}"))?;
    let digest_b = canonical_digest(&source).map_err(|e| format!("valid test input: {e:?}"))?;
    check_assert_eq!(
        digest_a,
        digest_b,
        "INV-ASK-007: Set-only digest must be deterministic"
    );
    Ok(())
}

#[test]
fn canonical_digest_produces_distinct_digests_when_set_output_differs() -> Result<(), String> {
    let source_a = set_source("x", "1");
    let source_b = set_source("y", "1");
    let digest_a = canonical_digest(&source_a).map_err(|e| format!("valid test input: {e:?}"))?;
    let digest_b = canonical_digest(&source_b).map_err(|e| format!("valid test input: {e:?}"))?;
    check_assert_ne!(
        digest_a,
        digest_b,
        "TC-005: different Set output names must produce distinct digests"
    );
    Ok(())
}

#[test]
fn canonical_digest_produces_distinct_digests_when_set_value_differs() -> Result<(), String> {
    let source_a = set_source("x", "1");
    let source_b = set_source("x", "2");
    let digest_a = canonical_digest(&source_a).map_err(|e| format!("valid test input: {e:?}"))?;
    let digest_b = canonical_digest(&source_b).map_err(|e| format!("valid test input: {e:?}"))?;
    check_assert_ne!(
        digest_a,
        digest_b,
        "TC-005: different Set values must produce distinct digests"
    );
    Ok(())
}

#[test]
fn canonical_digest_produces_valid_digest_for_finish_string_only_source() -> Result<(), String> {
    let source = finish_source_string("done");
    let digest = canonical_digest(&source).map_err(|e| format!("valid test input: {e:?}"))?;
    check_assert_eq!(
        digest.as_bytes().len(),
        32,
        "INV-ASK-007: Finish(String)-only source must produce valid 32-byte digest"
    );
    Ok(())
}

#[test]
fn canonical_digest_produces_valid_digest_for_finish_integer_only_source() -> Result<(), String> {
    let source = finish_source_integer(0);
    let digest = canonical_digest(&source).map_err(|e| format!("valid test input: {e:?}"))?;
    check_assert_eq!(
        digest.as_bytes().len(),
        32,
        "INV-ASK-007: Finish(Integer)-only source must produce valid 32-byte digest"
    );
    Ok(())
}

#[test]
fn canonical_digest_is_deterministic_for_finish_source() -> Result<(), String> {
    let source = finish_source_string("result");
    let digest_a = canonical_digest(&source).map_err(|e| format!("valid test input: {e:?}"))?;
    let digest_b = canonical_digest(&source).map_err(|e| format!("valid test input: {e:?}"))?;
    check_assert_eq!(
        digest_a,
        digest_b,
        "INV-ASK-007: Finish digest must be deterministic"
    );
    Ok(())
}

#[test]
fn canonical_digest_produces_distinct_digests_when_finish_result_string_differs()
-> Result<(), String> {
    let source_a = finish_source_string("done_a");
    let source_b = finish_source_string("done_b");
    let digest_a = canonical_digest(&source_a).map_err(|e| format!("valid test input: {e:?}"))?;
    let digest_b = canonical_digest(&source_b).map_err(|e| format!("valid test input: {e:?}"))?;
    check_assert_ne!(
        digest_a,
        digest_b,
        "TC-005: different Finish(String) results must produce distinct digests"
    );
    Ok(())
}

#[test]
fn canonical_digest_produces_distinct_digests_when_finish_result_integer_differs()
-> Result<(), String> {
    let source_a = finish_source_integer(0);
    let source_b = finish_source_integer(1);
    let digest_a = canonical_digest(&source_a).map_err(|e| format!("valid test input: {e:?}"))?;
    let digest_b = canonical_digest(&source_b).map_err(|e| format!("valid test input: {e:?}"))?;
    check_assert_ne!(
        digest_a,
        digest_b,
        "TC-005: different Finish(Integer) results must produce distinct digests"
    );
    Ok(())
}

#[test]
fn canonical_digest_finish_string_vs_integer_produce_distinct_digests() -> Result<(), String> {
    let source_a = finish_source_string("0");
    let source_b = finish_source_integer(0);
    let digest_a = canonical_digest(&source_a).map_err(|e| format!("valid test input: {e:?}"))?;
    let digest_b = canonical_digest(&source_b).map_err(|e| format!("valid test input: {e:?}"))?;
    check_assert_ne!(
        digest_a,
        digest_b,
        "TC-005: Finish(String) and Finish(Integer) must produce distinct digests"
    );
    Ok(())
}

#[test]
fn canonical_digest_is_deterministic_for_set_finish_source() -> Result<(), String> {
    let source = set_finish_source();
    let d1 = canonical_digest(&source).map_err(|e| format!("valid test input: {e:?}"))?;
    let d2 = canonical_digest(&source).map_err(|e| format!("valid test input: {e:?}"))?;
    let d3 = canonical_digest(&source).map_err(|e| format!("valid test input: {e:?}"))?;
    check_assert_eq!(d1, d2);
    check_assert_eq!(d1, d3);
    Ok(())
}

#[test]
fn canonical_digest_produces_distinct_digests_when_step_order_differs_set_vs_finish()
-> Result<(), String> {
    let source_a = set_finish_source();
    use vb_compile::{ScalarValue, StepAst, StepPrimitive, TriggerAst, WorkflowSource};
    use vb_yaml::yaml_ast::types::WorkflowSourceParts;
    let source_b = WorkflowSource::new(WorkflowSourceParts {
        version: "velvet-ballistics/v1".to_string(),
        name: "test_set_finish_workflow".to_string(),
        trigger: TriggerAst::Manual,
        inputs: vec![],
        vars: vec![],
        secrets: vec![],
        steps: vec![
            StepAst {
                id: "finish_1".to_string(),
                name: None,
                condition: None,
                primitive: StepPrimitive::Finish {
                    result: ScalarValue::String("done".to_string()),
                },
                with: None,
                retry: None,
                on_error: None,
                then: None,
            },
            StepAst {
                id: "set_1".to_string(),
                name: None,
                condition: None,
                primitive: StepPrimitive::Set {
                    output: "x".to_string(),
                    value: "1".to_string(),
                },
                with: None,
                retry: None,
                on_error: None,
                then: None,
            },
        ],
        result: None,
        examples: vec![],
    });
    let digest_a = canonical_digest(&source_a).map_err(|e| format!("valid test input: {e:?}"))?;
    let digest_b = canonical_digest(&source_b).map_err(|e| format!("valid test input: {e:?}"))?;
    check_assert_ne!(
        digest_a,
        digest_b,
        "Step order matters: Set→Finish must produce different digest than Finish→Set"
    );
    Ok(())
}
