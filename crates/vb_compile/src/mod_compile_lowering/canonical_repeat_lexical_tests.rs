use crate::{CompileError, compile_workflow};
use vb_core::workflow::{NodeContinuation, NodeOutput};
use vb_core::{CompiledNode, CompiledNodeKind, CompiledWorkflow, SlotIdx, StepIdx};
const HEADER: &str = "version: velvet-ballistics/v1\nname: repeat_edge\nwhen: {manual: {}}\n";
fn compile(text: &str) -> Result<CompiledWorkflow, String> {
    compile_workflow(text.as_bytes()).map_err(|e| format!("compile: {e:?}"))
}
fn node(workflow: &CompiledWorkflow, id: u16) -> Result<&CompiledNode, String> {
    workflow
        .node(StepIdx::new(id))
        .ok_or_else(|| format!("missing node {id}"))
}
fn output(workflow: &CompiledWorkflow, id: u16) -> Result<SlotIdx, String> {
    node(workflow, id)?
        .output
        .slot()
        .ok_or_else(|| format!("missing output {id}"))
}
fn rejects(text: &str, predicate: impl Fn(&CompileError) -> bool) -> Result<(), String> {
    let errors = match compile_workflow(text.as_bytes()) {
        Ok(_) => return Err("unexpected source acceptance".to_owned()),
        Err(errors) => errors,
    };
    if errors.0.iter().any(predicate) {
        Ok(())
    } else {
        Err(format!("wrong diagnostic: {errors:?}"))
    }
}
fn repeat_source(body: &str, attempts: u16) -> String {
    format!(
        "{HEADER}steps:\n  - id: s\n    set: {{output: seed, value: '1'}}\n  - id: r\n    repeat:\n      max_attempts: {attempts}\n      steps:\n{body}  - id: done\n    finish: {{result: '$seed'}}\n"
    )
}
#[test]
fn nested_repeat_counters_do_not_alias_body_outputs() -> Result<(), String> {
    let body = "        - id: inner\n          repeat:\n            max_attempts: 1\n            steps:\n              - id: leaf\n                set: {output: inside, value: '7'}\n";
    let workflow = compile(&repeat_source(body, 1))?;
    let outer = output(&workflow, 1)?;
    let inner = output(&workflow, 2)?;
    let leaf = output(&workflow, 3)?;
    assert_ne!(outer, inner);
    assert_ne!(outer, leaf);
    assert_ne!(inner, leaf);
    assert_eq!(node(&workflow, 6)?.output, NodeOutput::Slot(outer));
    assert_eq!(node(&workflow, 4)?.output, NodeOutput::Slot(inner));
    Ok(())
}

#[test]
fn repeat_duplicate_output_inside_body_is_rejected() -> Result<(), String> {
    let body = "        - id: a\n          set: {output: dup, value: '1'}\n        - id: b\n          set: {output: dup, value: '2'}\n";
    rejects(
        &repeat_source(body, 1),
        |e| matches!(e, CompileError::DuplicateOutputName { name } if name.as_ref() == "dup"),
    )
}

#[test]
fn repeat_duplicate_step_id_inside_body_is_rejected() -> Result<(), String> {
    let body = "        - id: same\n          set: {output: a, value: '1'}\n        - id: same\n          set: {output: b, value: '2'}\n";
    rejects(&repeat_source(body, 1), |e| {
        matches!(e, CompileError::DuplicateStepId { .. })
    })
}

#[test]
fn nested_repeat_forward_reference_is_rejected() -> Result<(), String> {
    let body = "        - id: outer_inner\n          repeat:\n            max_attempts: 1\n            steps:\n              - id: a\n                set: {output: x, value: '$later'}\n              - id: b\n                set: {output: later, value: '7'}\n";
    rejects(
        &repeat_source(body, 1),
        |e| matches!(e, CompileError::UnknownReferenceName { name, .. } if name.as_ref() == "later"),
    )
}

#[test]
fn nested_repeat_inner_alias_does_not_escape() -> Result<(), String> {
    let body = "        - id: inner\n          repeat:\n            max_attempts: 1\n            steps:\n              - id: leaf\n                set: {output: secret, value: '7'}\n        - id: grab\n          set: {output: grabbed, value: '$secret'}\n";
    rejects(
        &repeat_source(body, 1),
        |e| matches!(e, CompileError::UnknownReferenceName { name, .. } if name.as_ref() == "secret"),
    )
}

#[test]
fn nested_repeat_unknown_step_reference_is_rejected() -> Result<(), String> {
    let body = "        - id: inner\n          repeat:\n            max_attempts: 1\n            steps:\n              - id: leaf\n                set: {output: x, value: '$step.missing'}\n";
    rejects(&repeat_source(body, 1), |e| {
        matches!(
            e,
            CompileError::UnknownReferenceName { kind, name, .. }
                if *kind == "step" && name.as_ref() == "missing"
        )
    })
}

#[test]
fn repeat_zero_attempts_and_empty_body_are_rejected() -> Result<(), String> {
    let valid = "        - id: a\n          set: {output: x, value: '1'}\n";
    rejects(
        &repeat_source(valid, 0),
        |e| matches!(e, CompileError::StepFieldShape { field, .. } if *field == "repeat.max_attempts"),
    )?;
    let empty_source = format!(
        "{HEADER}steps:\n  - id: s\n    set: {{output: seed, value: '1'}}\n  - id: r\n    repeat:\n      max_attempts: 2\n      steps: []\n  - id: done\n    finish: {{result: '$seed'}}\n"
    );
    rejects(
        &empty_source,
        |e| matches!(e, CompileError::StepFieldShape { field, .. } if *field == "steps"),
    )
}

#[test]
fn nested_repeat_check_routes_bind_to_owning_body() -> Result<(), String> {
    let body = "        - id: inner\n          repeat:\n            max_attempts: 2\n            steps:\n              - id: leaf\n                set: {output: x, value: '1'}\n        - id: after\n          set: {output: z, value: '2'}\n";
    let workflow = compile(&repeat_source(body, 3))?;
    assert_eq!(workflow.to_parts().nodes.len(), 10);
    assert_eq!(
        node(&workflow, 4)?.routing.next,
        NodeContinuation::Step(StepIdx::new(3))
    );
    assert_eq!(
        node(&workflow, 7)?.routing.next,
        NodeContinuation::Step(StepIdx::new(2))
    );
    assert_eq!(
        node(&workflow, 7)?.kind,
        CompiledNodeKind::RepeatCheck {
            attempt_slot: output(&workflow, 1)?,
            done: StepIdx::new(8),
        }
    );
    Ok(())
}

#[test]
fn repeat_max_attempts_cap_is_preserved() -> Result<(), String> {
    let body = "        - id: a\n          set: {output: x, value: '1'}\n";
    let workflow = compile(&repeat_source(body, 65535))?;
    assert_eq!(
        node(&workflow, 1)?.kind,
        CompiledNodeKind::RepeatStart {
            max_attempts: 65535.into(),
            body: StepIdx::new(2),
            done: StepIdx::new(4),
        }
    );
    Ok(())
}
