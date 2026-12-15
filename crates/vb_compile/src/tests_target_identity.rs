use crate::{WorkflowSource, compile_source};
use vb_yaml::yaml_ast::types::{StepAst, StepPrimitive, TriggerAst, WorkflowSourceParts};

fn source_set(name: &str, var: &str, value: u64) -> WorkflowSource {
    let steps = vec![StepAst {
        id: "step1".to_string(),
        name: None,
        condition: None,
        primitive: StepPrimitive::Set {
            output: var.to_string(),
            value: value.to_string(),
        },
        with: None,
        retry: None,
        on_error: None,
        then: None,
    }];
    WorkflowSource::new(WorkflowSourceParts {
        version: "velvet-ballistics/v1".to_string(),
        name: name.to_string(),
        trigger: TriggerAst::Manual,
        inputs: vec![],
        vars: vec![],
        secrets: vec![],
        steps,
        result: None,
        examples: vec![],
    })
}

#[test]
fn a_b_a_isolated_source_compilation() -> Result<(), Box<dyn std::error::Error>> {
    let source_a = source_set("workflow_a", "greeting", 1);
    let compiled_a = compile_source(&source_a)?;
    let digest_a = compiled_a.semantic_source_identity();

    let source_b = source_set("workflow_b", "greeting", 2);
    let compiled_b = compile_source(&source_b)?;
    let digest_b = compiled_b.semantic_source_identity();

    check_assert_ne!(
        digest_a,
        digest_b,
        "different sources must have different semantic_source_identity"
    );

    let source_a_again = source_set("workflow_a", "greeting", 1);
    let compiled_a_again = compile_source(&source_a_again)?;
    let digest_a_again = compiled_a_again.semantic_source_identity();

    check_assert_eq!(
        digest_a,
        digest_a_again,
        "same source must produce same semantic_source_identity"
    );

    check_assert_ne!(
        digest_a_again,
        digest_b,
        "rebuilding A must still differ from B"
    );
    Ok(())
}

#[test]
fn artifact_identity_bound_to_source() -> Result<(), Box<dyn std::error::Error>> {
    let source = source_set("test", "x", 42);
    let compiled = compile_source(&source)?;

    check_condition!(compiled.semantic_source_identity().is_some());

    let identity = compiled
        .semantic_source_identity()
        .ok_or("expected semantic source identity")?;
    check_assert_eq!(identity.as_bytes().len(), 32);
    Ok(())
}

#[test]
fn identity_changes_with_any_source_change() -> Result<(), Box<dyn std::error::Error>> {
    let source_v1 = source_set("test", "x", 10);
    let source_v2 = source_set("test", "x", 20);

    let compiled_v1 = compile_source(&source_v1)?;
    let compiled_v2 = compile_source(&source_v2)?;

    let identity_v1 = compiled_v1
        .semantic_source_identity()
        .ok_or("expected semantic source identity")?;
    let identity_v2 = compiled_v2
        .semantic_source_identity()
        .ok_or("expected semantic source identity")?;

    check_assert_ne!(
        identity_v1,
        identity_v2,
        "changing one input must change the entire artifact identity"
    );
    Ok(())
}
