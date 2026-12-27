#![forbid(unsafe_code)]

#[macro_use]
#[path = "common/checks.rs"]
mod checks;

use vb_compile::{CompileError, CompileErrors, compile_workflow};
use vb_core::workflow::{CompiledNode, CompiledNodeKind, CompiledWorkflow, WorkflowIrProfile};
use vb_core::{SlotIdx, StepIdx};

const HEADER: &str = "version: velvet-ballistics/v1\nname: parallel_for_each\nwhen: {manual: {}}\n";

fn source(at_once: Option<&str>) -> String {
    let at_once = at_once.map_or_else(String::new, |value| format!("      at_once: {value}\n"));
    format!(
        "{HEADER}inputs:\n  items: {{is: list, of: any, max: 4}}\nsteps:\n  - id: seed\n    set: {{output: base, value: '42'}}\n  - id: outer\n    for_each:\n      input: '$input.items'\n      variable: entry\n{at_once}      steps:\n        - id: leaf\n          set: {{output: picked, value: '$entry'}}\n  - id: done\n    finish: {{result: '$base'}}\n"
    )
}

fn nested_source(inner_at_once: &str) -> String {
    format!(
        "{HEADER}inputs:\n  outer_items: {{is: list, of: any, max: 4}}\n  inner_items: {{is: list, of: any, max: 4}}\nsteps:\n  - id: seed\n    set: {{output: base, value: '42'}}\n  - id: outer\n    for_each:\n      input: '$input.outer_items'\n      variable: entry\n      steps:\n        - id: inner\n          for_each:\n            input: '$input.inner_items'\n            variable: sub\n            at_once: {inner_at_once}\n            steps:\n              - id: leaf\n                set: {{output: picked, value: '$sub'}}\n  - id: done\n    finish: {{result: '$base'}}\n"
    )
}

fn compile(text: &str) -> Result<CompiledWorkflow, CompileErrors> {
    compile_workflow(text.as_bytes())
}

fn nodes(workflow: &CompiledWorkflow) -> Vec<&CompiledNode> {
    (0..workflow.node_count())
        .filter_map(|index| workflow.node(StepIdx::new(index)))
        .collect()
}

fn find<F>(workflow: &CompiledWorkflow, predicate: F) -> Option<&CompiledNode>
where
    F: Fn(&CompiledNodeKind) -> bool,
{
    nodes(workflow)
        .into_iter()
        .find(|node| predicate(&node.kind))
}

fn concurrent_start(node: &CompiledNode) -> Option<(SlotIdx, u16, StepIdx, StepIdx)> {
    match node.kind {
        CompiledNodeKind::ForEachConcurrentStart {
            input,
            at_once,
            body,
            join,
            ..
        } => Some((input, at_once.get(), body, join)),
        _ => None,
    }
}

#[test]
fn serial_default_and_explicit_one_keep_legacy_profile() -> Result<(), String> {
    let default = compile(&source(None)).map_err(|errors| format!("{errors:?}"))?;
    let explicit = compile(&source(Some("1"))).map_err(|errors| format!("{errors:?}"))?;

    check_assert_eq!(default.ir_profile(), WorkflowIrProfile::LegacyV2);
    check_assert_eq!(explicit.ir_profile(), WorkflowIrProfile::LegacyV2);
    check_assert_eq!(default.digest(), explicit.digest());
    check_assert_eq!(nodes(&default).len(), 9);
    check_condition!(
        find(&default, |kind| matches!(
            kind,
            CompiledNodeKind::ForEachStart { .. }
        ))
        .is_some()
    );
    check_condition!(
        find(&default, |kind| matches!(
            kind,
            CompiledNodeKind::ForEachConcurrentStart { .. }
        ))
        .is_none()
    );
    Ok(())
}

#[test]
fn at_once_two_selects_concurrent_profile_and_geometry() -> Result<(), String> {
    let workflow = compile(&source(Some("2"))).map_err(|errors| format!("{errors:?}"))?;

    check_assert_eq!(workflow.ir_profile(), WorkflowIrProfile::ConcurrentV3);
    check_assert_eq!(nodes(&workflow).len(), 6);
    check_condition!(
        find(&workflow, |kind| matches!(
            kind,
            CompiledNodeKind::ForEachStart { .. }
        ))
        .is_none()
    );
    let start = find(&workflow, |kind| {
        matches!(kind, CompiledNodeKind::ForEachConcurrentStart { .. })
    })
    .ok_or("missing concurrent start")?;
    let (_, at_once, body, join) = concurrent_start(start).ok_or("start kind")?;
    check_assert_eq!(at_once, 2);
    check_assert_eq!(body, StepIdx::new(2));
    check_assert_eq!(join, StepIdx::new(4));

    let body_node = workflow.node(body).ok_or("missing body")?;
    let body_output = body_node.output.slot().ok_or("missing body output")?;
    let lane_end = workflow.node(StepIdx::new(3)).ok_or("missing lane end")?;
    check_assert_eq!(
        lane_end.kind,
        CompiledNodeKind::ConcurrentLaneEnd {
            owner: start.id,
            result: Some(body_output),
        }
    );
    check_assert_eq!(lane_end.routing.next.step(), Some(join));
    let group_join = workflow.node(join).ok_or("missing join")?;
    check_assert_eq!(
        group_join.kind,
        CompiledNodeKind::ConcurrentGroupJoin { owner: start.id }
    );
    check_assert_eq!(group_join.routing.next.step(), Some(StepIdx::new(5)));
    Ok(())
}

/// A bound the engine cannot honour is refused, never lowered in silence.
#[test]
fn at_once_above_the_limit_is_refused_and_the_limit_itself_is_kept() -> Result<(), String> {
    let largest = compile(&source(Some("64"))).map_err(|errors| format!("{errors:?}"))?;
    let start = find(&largest, |kind| {
        matches!(kind, CompiledNodeKind::ForEachConcurrentStart { .. })
    })
    .ok_or("missing concurrent start")?;
    let (_, at_once, _, _) = concurrent_start(start).ok_or("start kind")?;
    check_assert_eq!(at_once, 64);
    for refused in ["65", "4294967295"] {
        let Err(errors) = compile(&source(Some(refused))) else {
            return Err(format!("at_once {refused} must be refused"));
        };
        check_condition!(matches!(
            errors.0.as_slice(),
            [vb_compile::CompileError::StepFieldShape { field, .. }]
                if *field == "for_each.at_once"
        ));
    }
    Ok(())
}

#[test]
fn nested_parallel_for_each_lowers_at_its_own_position() -> Result<(), String> {
    let workflow = compile(&nested_source("3")).map_err(|errors| format!("{errors:?}"))?;

    check_assert_eq!(workflow.ir_profile(), WorkflowIrProfile::ConcurrentV3);
    let serial = find(&workflow, |kind| {
        matches!(kind, CompiledNodeKind::ForEachStart { .. })
    })
    .ok_or("missing serial outer")?;
    let concurrent = find(&workflow, |kind| {
        matches!(kind, CompiledNodeKind::ForEachConcurrentStart { .. })
    })
    .ok_or("missing concurrent inner")?;
    check_condition!(concurrent.id > serial.id);
    let (_, at_once, _, _) = concurrent_start(concurrent).ok_or("start kind")?;
    check_assert_eq!(at_once, 3);
    Ok(())
}

#[test]
fn zero_at_once_keeps_exact_shape_diagnostic() -> Result<(), String> {
    let Err(errors) = compile(&source(Some("0"))) else {
        return Err("zero at_once must fail".to_owned());
    };

    check_condition!(errors.0.iter().any(|error| matches!(
        error,
        CompileError::StepFieldShape {
            field: "for_each.at_once",
            expected: "a positive concurrency upper bound",
            ..
        }
    )));
    Ok(())
}
