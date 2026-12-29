//! Replays FailureRouting.tla. A plan runs with every arena cap from too small to large
//! enough, so each step that allocates fails once, and every other kind fails on its operands.
use std::collections::BTreeSet;

use vb_core::replay::ReplayError;
use vb_core::replay::step::{ReplayAction, ReplayCollectStates, replay_step_with_collect};
use vb_core::{
    CompiledNodeKind, CompiledWorkflow, RunFrame, RunId, StepState, ValueStore, WorkflowDigest,
};

use crate::harness::{TestResult, compare_after_first_failure};

const BURN: usize = 40;
const SPARE: usize = 40;

fn plan(handler: bool, inputs: &str, body: &str) -> TestResult<CompiledWorkflow> {
    let burn = format!("{}$vars.xs{}", "append(".repeat(BURN), ", 1)".repeat(BURN));
    let route = if handler {
        "    on_error: {handler: rescue}\n"
    } else {
        ""
    };
    let source = format!(
        "version: velvet-ballistics/v1\nname: routing\nwhen: {{manual: {{}}}}\n{inputs}vars: {{zero: 0, one: 1, xs: [0, 1, 0]}}\nsteps:\n  - id: burn\n    set: {{output: burn, value: '{burn}'}}\n  - id: work\n{route}{body}  - id: rescue\n    set: {{output: rescue, value: '7'}}\n  - id: done\n    finish: {{result: '$vars.one'}}\n"
    );
    vb_compile::compile_workflow(source.as_bytes())
        .map_err(|error| format!("{error:?}\n{source}").into())
}

fn with_cap(plan: &CompiledWorkflow, cap: u16) -> TestResult<CompiledWorkflow> {
    let mut parts = plan.to_parts();
    parts.resource_contract.max_slots = cap;
    parts.digest = WorkflowDigest::from_bytes([0; 32]);
    let digest = blake3::hash(&postcard::to_allocvec(&parts)?);
    parts.digest = WorkflowDigest::from_bytes(digest.into());
    Ok(vb_core::workflow::try_from_parts_detected(parts)?)
}

const LEAF: &str = "          - id: leaf\n            set: {output: leaf, value: '1'}\n";
const INNER: &str = "        - id: leaf\n          set: {output: leaf, value: '1'}\n";

/// Bodies whose steps fail when the arena is full.
fn allocating() -> [String; 5] {
    [
        format!(
            "    for_each:\n      variable: entry\n      input: $vars.xs\n      steps:\n{INNER}"
        ),
        format!(
            "    collect:\n      variable: sheet\n      source: $vars.xs\n      pages: 3\n      items: 1\n      steps:\n{INNER}"
        ),
        format!(
            "    reduce:\n      variable: tally\n      input: $vars.xs\n      initial: '0'\n      steps:\n{INNER}"
        ),
        format!(
            "    together:\n      branches:\n        - label: a\n          steps:\n{}        - label: b\n          steps:\n{}",
            LEAF,
            LEAF.replace("leaf", "other")
        ),
        String::from("    do: {action: '0', with: {values: [3, 5]}}\n"),
    ]
}

const EXPRESSION: &str = "    set: {output: work, value: '1 / $vars.zero'}\n";

/// Bodies whose first step fails on its operands.
fn refusing() -> [(&'static str, &'static str); 5] {
    [
        ("", EXPRESSION),
        (
            "",
            "    if: '1 / $vars.zero > 0'\n    set: {output: work, value: '1'}\n",
        ),
        ("inputs: {bad: any}\n", "    ask: {prompt: '$input.bad'}\n"),
        (
            "inputs: {bad: any}\n",
            "    wait: {event: '$input.bad', timeout: '$vars.zero'}\n",
        ),
        (
            "inputs: {bad: any}\n",
            "    wait: {timeout: '$input.bad'}\n",
        ),
    ]
}

fn observe(plan: &CompiledWorkflow, seen: &mut BTreeSet<String>) -> TestResult {
    if let Some(failure) = compare_after_first_failure(plan)? {
        seen.insert(format!(
            "{}|{}|{}",
            failure.kind,
            if failure.handled { "handler" } else { "none" },
            if failure.routed { "routed" } else { "ended" }
        ));
    }
    Ok(())
}

// Rebuild the expression failure from the same plan as the journal sweep. The
// unhandled variant is the negative control: no failed row was committed.
fn replay_expression(plan: &CompiledWorkflow, handled: bool) -> TestResult<&'static str> {
    let mut frame = RunFrame::new(
        RunId::new(1),
        plan.entry(),
        plan.node_count(),
        plan.slot_count(),
    )?;
    let mut store = ValueStore::new();
    let mut states = ReplayCollectStates::new();
    for _ in 0..plan.node_count() {
        let node = plan.node(frame.pc()).ok_or("missing replay step")?;
        let before = frame.executed();
        let action = replay_step_with_collect(node, &mut frame, &mut store, plan, &mut states);
        let state = frame.step_state(node.id)?;
        if state == StepState::Failed || action.is_err() {
            if !matches!(node.kind, CompiledNodeKind::EvalExpr { .. }) {
                return Err(format!("unexpected prefix failure at {:?}", node.id).into());
            }
            return failure_row(node, handled, before, &frame, action);
        }
        if !matches!(action, Ok(ReplayAction::Continue(next)) if next == frame.pc()) {
            return Err(format!("expected expression failure, got {action:?}").into());
        }
    }
    Err("no expression failure on replay".into())
}

fn failure_row(
    node: &vb_core::CompiledNode,
    handled: bool,
    before: u64,
    frame: &RunFrame,
    action: Result<ReplayAction, ReplayError>,
) -> TestResult<&'static str> {
    let state = frame.step_state(node.id)?;
    match (handled, node.routing.error.handler(), action) {
        (true, Some(handler), Ok(ReplayAction::Continue(next)))
            if handler == next
                && frame.pc() == handler
                && state == StepState::Failed
                && frame.executed().checked_sub(before) == Some(1) =>
        {
            Ok("EvalExpr|handler|routed")
        }
        (false, None, Err(ReplayError::ExpressionEvalFailed { step }))
            if step == node.id
                && frame.pc() == step
                && state == StepState::Pending
                && frame.executed() == before =>
        {
            Ok("EvalExpr|none|ended")
        }
        other => Err(format!(
            "failure replay mismatch: {other:?}, {state:?}, pc {:?}",
            frame.pc()
        )
        .into()),
    }
}

fn compare_expression_replay(modelled: &BTreeSet<String>) -> TestResult {
    for handled in [true, false] {
        let row = replay_expression(&plan(handled, "", EXPRESSION)?, handled)?;
        if !modelled.contains(row) {
            return Err(format!("unmodelled frame replay {row}").into());
        }
    }
    Ok(())
}

#[test]
fn recovery_routes_every_failure_that_the_engine_routes() -> TestResult {
    let mut seen = BTreeSet::new();
    for handler in [true, false] {
        for body in allocating() {
            let plan = plan(handler, "", &body)?;
            let first = u16::try_from(BURN)?.max(plan.slot_count());
            for cap in first..=first.saturating_add(u16::try_from(SPARE)?) {
                observe(&with_cap(&plan, cap)?, &mut seen)?;
            }
        }
        for (inputs, body) in refusing() {
            observe(&plan(handler, inputs, body)?, &mut seen)?;
        }
    }
    let modelled: BTreeSet<String> = include_str!("../fixtures/failure_routing.txt")
        .lines()
        .map(String::from)
        .collect();
    compare_expression_replay(&modelled)?;
    if seen == modelled {
        return Ok(());
    }
    Err(format!(
        "only in the runtime {:?}, only in the model {:?}",
        seen.difference(&modelled).collect::<Vec<_>>(),
        modelled.difference(&seen).collect::<Vec<_>>()
    )
    .into())
}
