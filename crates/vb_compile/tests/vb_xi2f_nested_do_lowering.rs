#[macro_use]
#[path = "common/checks.rs"]
mod checks;

use vb_compile::{CompileError, CompileErrors, compile_workflow};
use vb_core::CompiledWorkflow;

const HEADER: &str =
    "version: velvet-ballistics/v1\nname: nested_do_lowering\nwhen:\n  manual: {}\nsteps:\n";

#[test]
fn nested_do_in_repeat_body_lowers_to_final_ir() -> Result<(), String> {
    check_repeat_plan("\"0\"", 0)
}

fn check_repeat_plan(token: &str, expected: i64) -> Result<(), String> {
    let yaml = workflow_yaml(&format!(
        "  - id: retry\n    repeat:\n      max_attempts: 3\n      steps:\n        - id: action_step\n          do:\n            action: \"0\"\n            input: {token}\n  - id: done\n    finish:\n      result: 0\n"
    ));
    let workflow = compile_yaml(&yaml)?;
    let parts = workflow.to_parts();
    use vb_core::{ActionId, CompiledNodeKind as K, SlotIdx, StepIdx};
    check_assert_eq!(parts.entry, StepIdx::ZERO);
    check_assert_eq!(parts.slot_count, 5);
    check_assert_eq!(parts.nodes.len(), 8);
    check_assert_eq!(workflow.input_slots(), &[]);
    check_assert_eq!(
        parts.constants.as_ref(),
        &[
            vb_core::ConstValue::I64(expected),
            vb_core::ConstValue::I64(0)
        ]
    );
    assert_literal(&parts.nodes, 0, 0, 0)?;
    assert_literal(&parts.nodes, 6, 1, 4)?;
    for (index, kind, output, next) in [
        (
            1,
            K::RepeatStart {
                max_attempts: 3.into(),
                body: StepIdx::new(2),
                done: StepIdx::new(5),
            },
            Some(SlotIdx::new(1)),
            None,
        ),
        (
            2,
            K::Do {
                action: ActionId::new(0),
                input: SlotIdx::new(0),
            },
            Some(SlotIdx::new(2)),
            Some(StepIdx::new(3)),
        ),
        (
            3,
            K::Copy {
                source: SlotIdx::new(2),
            },
            Some(SlotIdx::new(3)),
            Some(StepIdx::new(4)),
        ),
        (
            4,
            K::RepeatCheck {
                attempt_slot: SlotIdx::new(1),
                done: StepIdx::new(5),
            },
            Some(SlotIdx::new(1)),
            Some(StepIdx::new(2)),
        ),
        (
            5,
            K::RepeatFinish {
                result: SlotIdx::new(3),
            },
            Some(SlotIdx::new(3)),
            Some(StepIdx::new(6)),
        ),
        (
            7,
            K::Finish {
                result: SlotIdx::new(4),
            },
            None,
            None,
        ),
    ] {
        assert_node(&parts.nodes, index, kind, output, next, None, None)?;
    }

    Ok(())
}

#[test]
fn nested_do_in_collect_body_lowers_to_final_ir() -> Result<(), String> {
    let steps = "  - id: collect_pages\n    collect:\n      variable: batch\n      source: \"$input.items\"\n      pages: 3\n      items: 5\n      steps:\n        - id: process\n          do:\n            action: \"0\"\n            input: \"1\"\n  - id: done\n    finish:\n      result: 0\n";
    reject_numeric_list(steps, 2)?;
    let yaml = workflow_yaml(steps);
    let workflow = compile_yaml(&yaml)?;
    let parts = workflow.to_parts();
    check_assert_eq!(parts.entry, vb_core::StepIdx::new(0));
    check_assert_eq!(parts.slot_count, 7);
    check_assert_eq!(parts.nodes.len(), 7);
    check_assert_eq!(
        parts.constants.as_ref(),
        &[vb_core::ConstValue::I64(1), vb_core::ConstValue::I64(0)]
    );
    check_assert_eq!(workflow.input_slots().len(), 2);
    assert_literal(&parts.nodes, 0, 0, 0)?;
    assert_literal(&parts.nodes, 5, 1, 6)?;
    assert_node(
        &parts.nodes,
        1,
        vb_core::CompiledNodeKind::CollectStart {
            source: vb_core::SlotIdx::new(1),
            limit: 15.into(),
            page_size: 5,
            body: vb_core::StepIdx::new(2),
            done: vb_core::StepIdx::new(4),
        },
        Some(vb_core::SlotIdx::new(3)),
        None,
        None,
        None,
    )?;
    assert_node(
        &parts.nodes,
        2,
        vb_core::CompiledNodeKind::Do {
            action: vb_core::ActionId::new(0),
            input: vb_core::SlotIdx::new(0),
        },
        Some(vb_core::SlotIdx::new(5)),
        Some(vb_core::StepIdx::new(3)),
        None,
        None,
    )?;
    assert_node(
        &parts.nodes,
        3,
        vb_core::CompiledNodeKind::CollectNext {
            collector_slot: vb_core::SlotIdx::new(3),
            body: vb_core::StepIdx::new(2),
            done: vb_core::StepIdx::new(4),
        },
        None,
        None,
        None,
        None,
    )?;
    assert_node(
        &parts.nodes,
        4,
        vb_core::CompiledNodeKind::CollectFinish {
            collector_slot: vb_core::SlotIdx::new(3),
        },
        Some(vb_core::SlotIdx::new(4)),
        Some(vb_core::StepIdx::new(5)),
        None,
        None,
    )?;
    assert_node(
        &parts.nodes,
        6,
        vb_core::CompiledNodeKind::Finish {
            result: vb_core::SlotIdx::new(6),
        },
        None,
        None,
        None,
        None,
    )?;

    Ok(())
}

#[test]
fn nested_do_in_for_each_body_lowers_to_final_ir() -> Result<(), String> {
    let yaml = workflow_yaml(
        "  - id: loop\n    for_each:\n      variable: entry\n      input: \"$input.items\"\n      at_once: 1\n      steps:\n        - id: process\n          do:\n            action: \"0\"\n            input: \"$input.payload\"\n  - id: done\n    finish:\n      result: $input.items\n",
    );
    let workflow = compile_yaml(&yaml)?;
    let parts = workflow.to_parts();
    use vb_core::{ActionId, CompiledNodeKind as K, ExprIdx, SlotIdx, StepIdx};
    check_assert_eq!(parts.entry, StepIdx::ZERO);
    check_assert_eq!(parts.slot_count, 7);
    check_assert_eq!(parts.nodes.len(), 8);
    for (index, kind, output, next) in [
        (
            0,
            K::BuildList {
                items: Box::new([]),
            },
            Some(SlotIdx::new(2)),
            Some(StepIdx::new(1)),
        ),
        (
            1,
            K::EvalExpr {
                expr: ExprIdx::new(0),
            },
            Some(SlotIdx::new(2)),
            Some(StepIdx::new(2)),
        ),
        (
            2,
            K::ForEachStart {
                input: SlotIdx::new(0),
                item_slot: SlotIdx::new(4),
                limit: 2.into(),
                body: StepIdx::new(3),
                done: StepIdx::new(6),
            },
            Some(SlotIdx::new(3)),
            None,
        ),
        (
            3,
            K::Do {
                action: ActionId::new(0),
                input: SlotIdx::new(1),
            },
            Some(SlotIdx::new(6)),
            Some(StepIdx::new(4)),
        ),
        (
            4,
            K::EvalExpr {
                expr: ExprIdx::new(1),
            },
            Some(SlotIdx::new(2)),
            Some(StepIdx::new(5)),
        ),
        (
            5,
            K::ForEachNext {
                iterator_slot: SlotIdx::new(3),
                body: StepIdx::new(3),
                done: StepIdx::new(6),
            },
            Some(SlotIdx::new(4)),
            None,
        ),
        (
            6,
            K::ForEachJoin {
                output: SlotIdx::new(2),
            },
            Some(SlotIdx::new(5)),
            Some(StepIdx::new(7)),
        ),
        (
            7,
            K::Finish {
                result: SlotIdx::new(0),
            },
            None,
            None,
        ),
    ] {
        assert_node(&parts.nodes, index, kind, output, next, None, None)?;
    }
    check_assert_eq!(parts.expressions.len(), 2);
    check_assert_eq!(
        parts.expressions.get(1).ok_or("append")?.ops.as_ref(),
        &[
            vb_core::ExprOp::LoadSlot(SlotIdx::new(2)),
            vb_core::ExprOp::LoadSlot(SlotIdx::new(6)),
            vb_core::ExprOp::Append
        ]
    );
    Ok(())
}

#[test]
fn nested_do_in_reduce_body_lowers_to_final_ir() -> Result<(), String> {
    let steps = "  - id: fold\n    reduce:\n      variable: acc\n      input: \"$input.items\"\n      initial: \"10\"\n      steps:\n        - id: add\n          do:\n            action: \"0\"\n            input: \"1\"\n  - id: done\n    finish:\n      result: 0\n";
    reject_numeric_list(steps, 3)?;
    let yaml = workflow_yaml(steps);
    let workflow = compile_yaml(&yaml)?;
    let parts = workflow.to_parts();
    check_assert_eq!(parts.entry, vb_core::StepIdx::new(0));
    check_assert_eq!(parts.slot_count, 9);
    check_assert_eq!(parts.nodes.len(), 9);
    check_assert_eq!(
        parts.constants.as_ref(),
        &[
            vb_core::ConstValue::I64(1),
            vb_core::ConstValue::I64(10),
            vb_core::ConstValue::I64(0)
        ]
    );
    check_assert_eq!(workflow.input_slots().len(), 2);
    assert_literal(&parts.nodes, 0, 0, 0)?;
    assert_literal(&parts.nodes, 7, 2, 8)?;
    assert_node(
        &parts.nodes,
        1,
        vb_core::CompiledNodeKind::Copy {
            source: vb_core::SlotIdx::new(1),
        },
        Some(vb_core::SlotIdx::new(3)),
        Some(vb_core::StepIdx::new(2)),
        None,
        None,
    )?;
    assert_node(
        &parts.nodes,
        2,
        vb_core::CompiledNodeKind::ReduceStart {
            limit: 2,
            input: vb_core::SlotIdx::new(3),
            accumulator: vb_core::SlotIdx::new(6),
            initial: vb_core::ConstIdx::new(1),
            body: vb_core::StepIdx::new(3),
            done: vb_core::StepIdx::new(6),
        },
        Some(vb_core::SlotIdx::new(5)),
        None,
        None,
        None,
    )?;
    assert_node(
        &parts.nodes,
        3,
        vb_core::CompiledNodeKind::Do {
            action: vb_core::ActionId::new(0),
            input: vb_core::SlotIdx::new(0),
        },
        Some(vb_core::SlotIdx::new(7)),
        Some(vb_core::StepIdx::new(4)),
        None,
        None,
    )?;
    assert_node(
        &parts.nodes,
        4,
        vb_core::CompiledNodeKind::Copy {
            source: vb_core::SlotIdx::new(7),
        },
        Some(vb_core::SlotIdx::new(6)),
        Some(vb_core::StepIdx::new(5)),
        None,
        None,
    )?;
    assert_node(
        &parts.nodes,
        5,
        vb_core::CompiledNodeKind::ReduceNext {
            iterator_slot: vb_core::SlotIdx::new(5),
            accumulator: vb_core::SlotIdx::new(6),
            body: vb_core::StepIdx::new(3),
            done: vb_core::StepIdx::new(6),
        },
        Some(vb_core::SlotIdx::new(4)),
        None,
        None,
        None,
    )?;
    assert_node(
        &parts.nodes,
        6,
        vb_core::CompiledNodeKind::ReduceFinish {
            accumulator: vb_core::SlotIdx::new(6),
        },
        Some(vb_core::SlotIdx::new(6)),
        Some(vb_core::StepIdx::new(7)),
        None,
        None,
    )?;
    assert_node(
        &parts.nodes,
        8,
        vb_core::CompiledNodeKind::Finish {
            result: vb_core::SlotIdx::new(8),
        },
        None,
        None,
        None,
        None,
    )?;

    Ok(())
}

#[test]
fn nested_do_99999_is_an_integer_above_the_slot_range() -> Result<(), String> {
    check_repeat_plan("\"99999\"", 99999)?;
    check_repeat_plan("99999", 99999)
}

fn assert_literal(
    nodes: &[vb_core::CompiledNode],
    id: u16,
    constant: u16,
    slot: u16,
) -> Result<(), String> {
    let next = id.checked_add(1).ok_or("literal step overflow")?;
    assert_node(
        nodes,
        id,
        vb_core::CompiledNodeKind::SetConst {
            value: vb_core::ConstIdx::new(constant),
        },
        Some(vb_core::SlotIdx::new(slot)),
        Some(vb_core::StepIdx::new(next)),
        None,
        None,
    )
}

fn reject_numeric_list(steps: &str, step: u16) -> Result<(), String> {
    let source = workflow_yaml(&steps.replace("$input.items", "0"));
    let Err(errors) = compile_workflow(source.as_bytes()) else {
        return Err("numeric literal accepted as a list".into());
    };
    check_assert_eq!(
        errors,
        CompileErrors(vec![CompileError::Validation(
            vb_validate::ValidationError::TypeMismatch {
                expected: "valid compiled slot flow".into(),
                found: format!("slot flow at StepIdx({step}), slot None: IncompatibleType"),
            }
        )])
    );
    Ok(())
}

#[test]
fn nested_do_in_together_branch_lowers_to_final_ir() -> Result<(), String> {
    let yaml = workflow_yaml(
        "  - id: fanout\n    together:\n      branches:\n        - label: left\n          steps:\n            - id: left_action\n              do:\n                action: \"0\"\n                input: \"0\"\n        - label: right\n          steps:\n            - id: right_action\n              do:\n                action: \"1\"\n                input: \"1\"\n  - id: done\n    finish:\n      result: 0\n",
    );
    let workflow = compile_yaml(&yaml)?;
    let parts = workflow.to_parts();
    check_assert_eq!(parts.entry, vb_core::StepIdx::new(0));
    check_assert_eq!(parts.slot_count, 7);
    check_assert_eq!(parts.nodes.len(), 12);
    check_assert_eq!(
        parts.constants.as_ref(),
        &[
            vb_core::ConstValue::I64(1),
            vb_core::ConstValue::I64(0),
            vb_core::ConstValue::I64(0)
        ]
    );
    check_assert_eq!(workflow.input_slots().len(), 0);
    assert_literal(&parts.nodes, 0, 0, 0)?;
    assert_literal(&parts.nodes, 1, 1, 1)?;
    assert_literal(&parts.nodes, 10, 2, 6)?;
    assert_node(
        &parts.nodes,
        2,
        vb_core::CompiledNodeKind::TogetherStart {
            branches: vec![vb_core::StepIdx::new(3), vb_core::StepIdx::new(6)].into_boxed_slice(),
            join: vb_core::StepIdx::new(9),
        },
        Some(vb_core::SlotIdx::new(2)),
        None,
        None,
        None,
    )?;
    assert_node(
        &parts.nodes,
        3,
        vb_core::CompiledNodeKind::TogetherBranch {
            branch: 0.into(),
            accumulator: vb_core::SlotIdx::new(2),
            entry: vb_core::StepIdx::new(4),
            join: vb_core::StepIdx::new(9),
        },
        None,
        None,
        None,
        None,
    )?;
    assert_node(
        &parts.nodes,
        4,
        vb_core::CompiledNodeKind::Do {
            action: vb_core::ActionId::new(0),
            input: vb_core::SlotIdx::new(1),
        },
        Some(vb_core::SlotIdx::new(4)),
        Some(vb_core::StepIdx::new(5)),
        None,
        None,
    )?;
    assert_node(
        &parts.nodes,
        5,
        vb_core::CompiledNodeKind::Copy {
            source: vb_core::SlotIdx::new(4),
        },
        Some(vb_core::SlotIdx::new(3)),
        Some(vb_core::StepIdx::new(6)),
        None,
        None,
    )?;
    assert_node(
        &parts.nodes,
        6,
        vb_core::CompiledNodeKind::TogetherBranch {
            branch: 1.into(),
            accumulator: vb_core::SlotIdx::new(2),
            entry: vb_core::StepIdx::new(7),
            join: vb_core::StepIdx::new(9),
        },
        Some(vb_core::SlotIdx::new(3)),
        None,
        None,
        None,
    )?;
    assert_node(
        &parts.nodes,
        7,
        vb_core::CompiledNodeKind::Do {
            action: vb_core::ActionId::new(1),
            input: vb_core::SlotIdx::new(0),
        },
        Some(vb_core::SlotIdx::new(5)),
        Some(vb_core::StepIdx::new(8)),
        None,
        None,
    )?;
    assert_node(
        &parts.nodes,
        8,
        vb_core::CompiledNodeKind::Copy {
            source: vb_core::SlotIdx::new(5),
        },
        Some(vb_core::SlotIdx::new(3)),
        Some(vb_core::StepIdx::new(9)),
        None,
        None,
    )?;
    assert_node(
        &parts.nodes,
        9,
        vb_core::CompiledNodeKind::TogetherJoin {
            branch_count: 2.into(),
            accumulator: vb_core::SlotIdx::new(2),
        },
        Some(vb_core::SlotIdx::new(3)),
        Some(vb_core::StepIdx::new(10)),
        None,
        None,
    )?;
    assert_node(
        &parts.nodes,
        11,
        vb_core::CompiledNodeKind::Finish {
            result: vb_core::SlotIdx::new(6),
        },
        None,
        None,
        None,
        None,
    )?;

    Ok(())
}

fn compile_yaml(yaml: &str) -> Result<CompiledWorkflow, String> {
    compile_workflow(yaml.as_bytes()).map_err(|errors| format_compile_errors(&errors))
}

fn format_compile_errors(errors: &CompileErrors) -> String {
    let mut message = String::new();
    for error in errors.iter() {
        if !message.is_empty() {
            message.push_str("; ");
        }
        message.push_str(error.code().as_str());
        message.push_str(": ");
        message.push_str(&error.to_string());
    }
    message
}

fn workflow_yaml(steps: &str) -> String {
    let header = if steps.contains("$input.items") {
        HEADER.replace(
            "steps:\n",
            "inputs:\n  items: {is: list, of: any, max: 2}\n  payload: {is: number}\nsteps:\n",
        )
    } else {
        HEADER.to_string()
    };
    let mut yaml = header;
    yaml.push_str(steps);
    yaml
}

fn assert_node(
    nodes: &[vb_core::CompiledNode],
    id: u16,
    kind: vb_core::CompiledNodeKind,
    output: Option<vb_core::SlotIdx>,
    next: Option<vb_core::StepIdx>,
    error_slot: Option<vb_core::SlotIdx>,
    on_error: Option<vb_core::StepIdx>,
) -> Result<(), String> {
    let actual = nodes
        .get(usize::from(id))
        .ok_or_else(|| format!("node {} not found", id))?;
    let error = match (on_error, error_slot) {
        (Some(handler), error_slot) => vb_core::workflow::ErrorRouting::Handler {
            handler,
            error_slot,
        },
        (None, None) => vb_core::workflow::ErrorRouting::None,
        (None, Some(_)) => return Err("error_slot without handler is unrepresentable".to_owned()),
    };
    let expected = vb_core::CompiledNode {
        retry: None,
        id: vb_core::StepIdx::new(id),
        kind,
        output: output.into(),
        routing: vb_core::workflow::NodeRouting {
            next: next.into(),
            error,
        },
    };
    check_assert_eq!(*actual, expected, "node {id} mismatch");
    Ok(())
}
