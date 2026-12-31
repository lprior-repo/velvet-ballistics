#[macro_use]
#[path = "common/checks.rs"]
mod checks;

use vb_compile::{
    CompileError, CompileErrors, compile_source, compile_workflow, parse_workflow_source,
};

const HEADER: &str =
    "version: velvet-ballistics/v1\nname: repeat_digest_unit\nwhen:\n  manual: {}\nsteps:\n";

fn workflow_yaml(steps: &str) -> String {
    let mut yaml = String::from(HEADER);
    yaml.push_str(steps);
    yaml
}

fn compile_workflow_from_steps(steps: &str) -> Result<vb_core::CompiledWorkflow, String> {
    let yaml = workflow_yaml(steps);
    compile_workflow(yaml.as_bytes()).map_err(|errors| {
        errors
            .iter()
            .map(|e| e.to_string())
            .collect::<Vec<_>>()
            .join("; ")
    })
}

fn compile_workflow_errors_from_steps(steps: &str) -> Result<CompileErrors, String> {
    let yaml = workflow_yaml(steps);
    match compile_workflow(yaml.as_bytes()) {
        Ok(workflow) => Err(format!(
            "expected compile error, got workflow with {} nodes",
            workflow.node_count()
        )),
        Err(errors) => Ok(errors),
    }
}

fn first_compile_error(errors: &CompileErrors) -> Result<&CompileError, String> {
    errors
        .first()
        .ok_or_else(|| String::from("CompileErrors contained no first error"))
}

fn compile_source_from_steps(steps: &str) -> Result<vb_core::CompiledWorkflow, String> {
    let yaml = workflow_yaml(steps);
    let source = parse_workflow_source(&yaml).map_err(|e| e.to_string())?;
    compile_source(&source).map_err(|errors| {
        errors
            .iter()
            .map(|e| e.to_string())
            .collect::<Vec<_>>()
            .join("; ")
    })
}

#[test]
fn test_repeat_max_attempts_changes_digest() -> Result<(), String> {
    let steps_3 = "  - id: retry\n    repeat:\n      max_attempts: 3\n      steps:\n        - id: attempt\n          set:\n            output: attempted\n            value: \"1\"\n  - id: done\n    finish:\n      result: 0\n";

    let steps_5 = "  - id: retry\n    repeat:\n      max_attempts: 5\n      steps:\n        - id: attempt\n          set:\n            output: attempted\n            value: \"1\"\n  - id: done\n    finish:\n      result: 0\n";

    let wf3 = compile_workflow_from_steps(steps_3)?;
    let wf5 = compile_workflow_from_steps(steps_5)?;

    check_assert_ne!(
        wf3.digest(),
        wf5.digest(),
        "repeat max_attempts 3 vs 5 must produce different WorkflowDigest"
    );
    Ok(())
}

#[test]
fn test_repeat_max_attempts_changes_digest_compile_source() -> Result<(), String> {
    let steps_3 = "  - id: retry\n    repeat:\n      max_attempts: 3\n      steps:\n        - id: attempt\n          set:\n            output: attempted\n            value: \"1\"\n  - id: done\n    finish:\n      result: 0\n";

    let steps_5 = "  - id: retry\n    repeat:\n      max_attempts: 5\n      steps:\n        - id: attempt\n          set:\n            output: attempted\n            value: \"1\"\n  - id: done\n    finish:\n      result: 0\n";

    let wf3 = compile_source_from_steps(steps_3)?;
    let wf5 = compile_source_from_steps(steps_5)?;

    check_assert_ne!(
        wf3.digest(),
        wf5.digest(),
        "repeat max_attempts 3 vs 5 must produce different WorkflowDigest (compile_source)"
    );
    Ok(())
}

#[test]
fn test_repeat_body_changes_digest() -> Result<(), String> {
    let steps_set = "  - id: retry\n    repeat:\n      max_attempts: 3\n      steps:\n        - id: a_set\n          set:\n            output: seen\n            value: \"1\"\n  - id: done\n    finish:\n      result: 0\n";

    let steps_diff = "  - id: retry\n    repeat:\n      max_attempts: 3\n      steps:\n        - id: a_set\n          set:\n            output: out99\n            value: \"99\"\n  - id: done\n    finish:\n      result: 0\n";

    let wf_set = compile_workflow_from_steps(steps_set)?;
    let wf_diff = compile_workflow_from_steps(steps_diff)?;

    check_assert_ne!(
        wf_set.digest(),
        wf_diff.digest(),
        "repeat body with different Set values must produce different WorkflowDigest"
    );
    Ok(())
}

#[test]
fn test_repeat_body_changes_digest_compile_source() -> Result<(), String> {
    let steps_set = "  - id: retry\n    repeat:\n      max_attempts: 3\n      steps:\n        - id: a_set\n          set:\n            output: seen\n            value: \"1\"\n  - id: done\n    finish:\n      result: 0\n";

    let steps_diff = "  - id: retry\n    repeat:\n      max_attempts: 3\n      steps:\n        - id: a_set\n          set:\n            output: out99\n            value: \"99\"\n  - id: done\n    finish:\n      result: 0\n";

    let wf_set = compile_source_from_steps(steps_set)?;
    let wf_diff = compile_source_from_steps(steps_diff)?;

    check_assert_ne!(
        wf_set.digest(),
        wf_diff.digest(),
        "repeat body with different Set values must produce different WorkflowDigest (compile_source)"
    );
    Ok(())
}

#[test]
fn test_repeat_max_attempts_two_differs_from_one() -> Result<(), String> {
    let steps_two = "  - id: retry\n    repeat:\n      max_attempts: 2\n      steps:\n        - id: attempt\n          set:\n            output: attempted\n            value: \"1\"\n  - id: done\n    finish:\n      result: 0\n";

    let steps_one = "  - id: retry\n    repeat:\n      max_attempts: 1\n      steps:\n        - id: attempt\n          set:\n            output: attempted\n            value: \"1\"\n  - id: done\n    finish:\n      result: 0\n";

    let wf2 = compile_workflow_from_steps(steps_two)?;
    let wf1 = compile_workflow_from_steps(steps_one)?;

    check_assert_ne!(
        wf2.digest(),
        wf1.digest(),
        "repeat max_attempts 2 vs 1 must produce different WorkflowDigest"
    );
    Ok(())
}

#[test]
fn test_repeat_max_attempts_max_differs_from_one() -> Result<(), String> {
    let steps_max = "  - id: retry\n    repeat:\n      max_attempts: 65535\n      steps:\n        - id: attempt\n          set:\n            output: attempted\n            value: \"1\"\n  - id: done\n    finish:\n      result: 0\n";

    let steps_one = "  - id: retry\n    repeat:\n      max_attempts: 1\n      steps:\n        - id: attempt\n          set:\n            output: attempted\n            value: \"1\"\n  - id: done\n    finish:\n      result: 0\n";

    let wf_max = compile_workflow_from_steps(steps_max)?;
    let wf1 = compile_workflow_from_steps(steps_one)?;

    check_assert_ne!(
        wf_max.digest(),
        wf1.digest(),
        "repeat max_attempts u16::MAX vs 1 must produce different WorkflowDigest"
    );
    Ok(())
}

#[test]
fn test_repeat_max_attempts_two_differs_from_max() -> Result<(), String> {
    let steps_two = "  - id: retry\n    repeat:\n      max_attempts: 2\n      steps:\n        - id: attempt\n          set:\n            output: attempted\n            value: \"1\"\n  - id: done\n    finish:\n      result: 0\n";

    let steps_max = "  - id: retry\n    repeat:\n      max_attempts: 65535\n      steps:\n        - id: attempt\n          set:\n            output: attempted\n            value: \"1\"\n  - id: done\n    finish:\n      result: 0\n";

    let wf2 = compile_workflow_from_steps(steps_two)?;
    let wf_max = compile_workflow_from_steps(steps_max)?;

    check_assert_ne!(
        wf2.digest(),
        wf_max.digest(),
        "repeat max_attempts 2 vs u16::MAX must produce different WorkflowDigest"
    );
    Ok(())
}

#[test]
fn test_repeat_multi_step_body_compiles_and_changes_digest()
-> Result<(), Box<dyn std::error::Error>> {
    let steps_multi = "  - id: retry\n    repeat:\n      max_attempts: 3\n      steps:\n        - id: a\n          set:\n            output: out1\n            value: \"10\"\n        - id: b\n          set:\n            output: out2\n            value: \"20\"\n        - id: c\n          set:\n            output: out3\n            value: \"30\"\n  - id: done\n    finish:\n      result: 0\n";

    let workflow = compile_workflow_from_steps(steps_multi)?;
    check_assert_eq!(workflow.node_count(), 9);

    let source_workflow = compile_source_from_steps(steps_multi)?;
    check_assert_eq!(workflow.to_parts(), source_workflow.to_parts());

    check_repeat_start(&workflow)?;
    check_set_a(&workflow)?;
    check_set_b(&workflow)?;
    check_set_c(&workflow)?;
    check_set_links_and_outputs(&workflow)?;
    check_repeat_check(&workflow)?;
    check_repeat_finish_and_terminal(&workflow)?;

    let variant = steps_multi.replace("\"30\"", "\"31\"");
    let workflow_variant = compile_workflow_from_steps(&variant)?;
    check_assert_ne!(workflow.digest(), workflow_variant.digest());

    let workflow_again = compile_workflow_from_steps(steps_multi)?;
    check_assert_eq!(workflow.digest(), workflow_again.digest());

    Ok(())
}

fn check_repeat_start(
    workflow: &vb_core::CompiledWorkflow,
) -> Result<(), Box<dyn std::error::Error>> {
    use vb_core::{CompiledNodeKind, StepIdx};
    let start = workflow
        .node(StepIdx::new(0))
        .ok_or("missing RepeatStart at 0")?;
    match &start.kind {
        CompiledNodeKind::RepeatStart {
            max_attempts,
            body,
            done,
        } => {
            check_assert_eq!(max_attempts.get(), 3);
            check_assert_eq!(*body, StepIdx::new(1));
            check_assert_eq!(*done, StepIdx::new(6));
        }
        other => return Err(format!("expected RepeatStart at 0, got {:?}", other).into()),
    }
    Ok(())
}

fn check_set_a(workflow: &vb_core::CompiledWorkflow) -> Result<(), Box<dyn std::error::Error>> {
    use vb_core::{CompiledNodeKind, ConstValue, StepIdx};
    let set_a = workflow.node(StepIdx::new(1)).ok_or("missing Set at 1")?;
    match &set_a.kind {
        CompiledNodeKind::SetConst { value, .. } => {
            let const_val = workflow
                .constant(*value)
                .ok_or("missing constant for set_a")?;
            match const_val {
                ConstValue::I64(10) => {}
                other => return Err(format!("expected I64(10) for set_a, got {:?}", other).into()),
            }
        }
        other => return Err(format!("expected SetConst at 1, got {:?}", other).into()),
    }
    Ok(())
}

fn check_set_b(workflow: &vb_core::CompiledWorkflow) -> Result<(), Box<dyn std::error::Error>> {
    use vb_core::{CompiledNodeKind, ConstValue, StepIdx};
    let set_b = workflow.node(StepIdx::new(2)).ok_or("missing Set at 2")?;
    match &set_b.kind {
        CompiledNodeKind::SetConst { value, .. } => {
            let const_val = workflow
                .constant(*value)
                .ok_or("missing constant for set_b")?;
            match const_val {
                ConstValue::I64(20) => {}
                other => return Err(format!("expected I64(20) for set_b, got {:?}", other).into()),
            }
        }
        other => return Err(format!("expected SetConst at 2, got {:?}", other).into()),
    }
    Ok(())
}

fn check_set_c(workflow: &vb_core::CompiledWorkflow) -> Result<(), Box<dyn std::error::Error>> {
    use vb_core::{CompiledNodeKind, ConstValue, StepIdx};
    let set_c = workflow.node(StepIdx::new(3)).ok_or("missing Set at 3")?;
    match &set_c.kind {
        CompiledNodeKind::SetConst { value, .. } => {
            let const_val = workflow
                .constant(*value)
                .ok_or("missing constant for set_c")?;
            match const_val {
                ConstValue::I64(30) => {}
                other => return Err(format!("expected I64(30) for set_c, got {:?}", other).into()),
            }
        }
        other => return Err(format!("expected SetConst at 3, got {:?}", other).into()),
    }
    Ok(())
}

fn check_set_links_and_outputs(
    workflow: &vb_core::CompiledWorkflow,
) -> Result<(), Box<dyn std::error::Error>> {
    use vb_core::StepIdx;
    let set_a = workflow.node(StepIdx::new(1)).ok_or("missing Set at 1")?;
    let set_b = workflow.node(StepIdx::new(2)).ok_or("missing Set at 2")?;
    let set_c = workflow.node(StepIdx::new(3)).ok_or("missing Set at 3")?;

    check_assert_eq!(
        set_a.routing.next,
        vb_core::workflow::NodeContinuation::Step(StepIdx::new(2))
    );
    check_assert_eq!(
        set_b.routing.next,
        vb_core::workflow::NodeContinuation::Step(StepIdx::new(3))
    );
    check_assert_eq!(
        set_c.routing.next,
        vb_core::workflow::NodeContinuation::Step(StepIdx::new(4))
    );

    check_condition!(set_a.output.slot().is_some());
    check_condition!(set_b.output.slot().is_some());
    check_condition!(set_c.output.slot().is_some());
    check_assert_ne!(set_a.output, set_b.output);
    check_assert_ne!(set_b.output, set_c.output);
    check_assert_ne!(set_a.output, set_c.output);
    Ok(())
}

fn check_repeat_check(
    workflow: &vb_core::CompiledWorkflow,
) -> Result<(), Box<dyn std::error::Error>> {
    use vb_core::{CompiledNodeKind, StepIdx};
    let start = workflow
        .node(StepIdx::new(0))
        .ok_or("missing RepeatStart at 0")?;
    let check = workflow
        .node(StepIdx::new(5))
        .ok_or("missing RepeatCheck at 5")?;
    check_assert_eq!(
        check.routing.next,
        vb_core::workflow::NodeContinuation::Step(StepIdx::new(1))
    );
    check_assert_eq!(check.output, start.output);
    match &check.kind {
        CompiledNodeKind::RepeatCheck { attempt_slot, done } => {
            check_assert_eq!(
                *attempt_slot,
                start.output.slot().ok_or("missing start output")?
            );
            check_assert_eq!(*done, StepIdx::new(6));
        }
        other => return Err(format!("expected RepeatCheck at 5, got {:?}", other).into()),
    }
    Ok(())
}

fn check_repeat_finish_and_terminal(
    workflow: &vb_core::CompiledWorkflow,
) -> Result<(), Box<dyn std::error::Error>> {
    use vb_core::{CompiledNodeKind, StepIdx};
    let set_c = workflow.node(StepIdx::new(3)).ok_or("missing Set at 3")?;
    let repeat_finish = workflow
        .node(StepIdx::new(6))
        .ok_or("missing RepeatFinish at 6")?;
    let copy = workflow
        .node(StepIdx::new(4))
        .ok_or("missing result Copy")?;
    check_assert_eq!(
        copy.kind,
        CompiledNodeKind::Copy {
            source: set_c.output.slot().ok_or("missing set_c output")?
        }
    );
    check_assert_ne!(copy.output, set_c.output);
    check_assert_eq!(
        copy.routing.next,
        vb_core::workflow::NodeContinuation::Step(StepIdx::new(5))
    );
    match &repeat_finish.kind {
        CompiledNodeKind::RepeatFinish { result } => {
            check_assert_eq!(*result, copy.output.slot().ok_or("missing result output")?);
            check_assert_eq!(repeat_finish.output, copy.output);
        }
        other => return Err(format!("expected RepeatFinish at 6, got {:?}", other).into()),
    }
    check_assert_eq!(
        repeat_finish.routing.next,
        vb_core::workflow::NodeContinuation::Step(StepIdx::new(7))
    );

    let literal = workflow
        .node(StepIdx::new(7))
        .ok_or("missing literal result")?;
    let CompiledNodeKind::SetConst { value } = literal.kind else {
        return Err("expected SetConst at 7".into());
    };
    check_assert_eq!(
        workflow.to_parts().constants.get(value.as_usize()),
        Some(&vb_core::ConstValue::I64(0))
    );
    check_assert_eq!(literal.routing.next.step(), Some(StepIdx::new(8)));
    let terminal = workflow
        .node(StepIdx::new(8))
        .ok_or("missing Finish at 8")?;
    check_assert_eq!(
        terminal.kind,
        CompiledNodeKind::Finish {
            result: literal.output.slot().ok_or("missing literal slot")?
        }
    );
    check_assert_eq!(
        terminal.routing.next,
        vb_core::workflow::NodeContinuation::End
    );
    Ok(())
}

#[test]
fn test_repeat_same_config_same_digest() -> Result<(), String> {
    let steps = "  - id: retry\n    repeat:\n      max_attempts: 3\n      steps:\n        - id: attempt\n          set:\n            output: attempted\n            value: \"1\"\n  - id: done\n    finish:\n      result: 0\n";

    let wf1 = compile_workflow_from_steps(steps)?;
    let wf2 = compile_workflow_from_steps(steps)?;

    check_assert_eq!(
        wf1.digest(),
        wf2.digest(),
        "identical repeat config must produce identical WorkflowDigest"
    );
    Ok(())
}

#[test]
fn test_repeat_same_config_same_digest_compile_source() -> Result<(), String> {
    let steps = "  - id: retry\n    repeat:\n      max_attempts: 3\n      steps:\n        - id: attempt\n          set:\n            output: attempted\n            value: \"1\"\n  - id: done\n    finish:\n      result: 0\n";

    let wf1 = compile_source_from_steps(steps)?;
    let wf2 = compile_source_from_steps(steps)?;

    check_assert_eq!(
        wf1.digest(),
        wf2.digest(),
        "identical repeat config must produce identical WorkflowDigest (compile_source)"
    );
    Ok(())
}

#[test]
fn test_repeat_different_set_output_changes_digest() -> Result<(), String> {
    let steps_out1 = "  - id: retry\n    repeat:\n      max_attempts: 3\n      steps:\n        - id: step_a\n          set:\n            output: out1\n            value: \"10\"\n  - id: done\n    finish:\n      result: 0\n";

    let steps_out2 = "  - id: retry\n    repeat:\n      max_attempts: 3\n      steps:\n        - id: step_a\n          set:\n            output: out2\n            value: \"10\"\n  - id: done\n    finish:\n      result: 0\n";

    let wf_out1 = compile_workflow_from_steps(steps_out1)?;
    let wf_out2 = compile_workflow_from_steps(steps_out2)?;

    check_assert_ne!(
        wf_out1.digest(),
        wf_out2.digest(),
        "different Set output fields in repeat body must produce different WorkflowDigest"
    );
    Ok(())
}

#[test]
fn test_repeat_empty_body_rejected_with_step_field_shape() -> Result<(), String> {
    let steps_empty = "  - id: retry\n    repeat:\n      max_attempts: 3\n      steps: []\n  - id: done\n    finish:\n      result: 0\n";

    let errors = compile_workflow_errors_from_steps(steps_empty)?;
    let first = first_compile_error(&errors)?;
    match first {
        CompileError::StepFieldShape {
            step,
            field,
            expected,
        } => check_assert_eq!((*step, *field, *expected), (0, "steps", "non-empty body")),
        other => {
            return Err(format!(
                "expected StepFieldShape for empty repeat body, got {other:?}"
            ));
        }
    }
    Ok(())
}

#[test]
fn test_repeat_same_config_same_digest_cross_path() -> Result<(), String> {
    let steps = "  - id: retry\n    repeat:\n      max_attempts: 3\n      steps:\n        - id: attempt\n          set:\n            output: attempted\n            value: \"1\"\n  - id: done\n    finish:\n      result: 0\n";

    let wf_wf = compile_workflow_from_steps(steps)?;
    let wf_src = compile_source_from_steps(steps)?;

    check_assert_eq!(
        wf_wf.digest(),
        wf_src.digest(),
        "compile_workflow and compile_source must produce identical digest for same input"
    );
    Ok(())
}
