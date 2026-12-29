use velvet_ballistics_workspace_tests::try_assert_eq;

#[path = "vb_f2_signal_body_results/support.rs"]
mod support;
use support::*;
use vb_core::SlotValue;
use vb_runtime::journal::RuntimeJournalEvent as E;

type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

const TAIL: &str =
    "      - id: tail\n        if: 'false'\n        set: {output: recovered, value: '7'}\n";

/// A for_each over `xs` whose body divides by each item. Item values of 0 fail and
/// the failing step is handled by `tail`, which the handler route reaches.
fn loop_source(xs: &[i64], at_once: Option<u8>) -> String {
    let items = xs.iter().map(i64::to_string).collect::<Vec<_>>().join(", ");
    let declarations = format!("vars: {{xs: [{items}]}}\n");
    let lanes = at_once.map_or_else(String::new, |n| format!("    at_once: {n}\n"));
    let body = format!(
        "- id: loop\n  for_each:\n    variable: entry\n    input: $vars.xs\n{lanes}    steps:\n      - id: projected\n        set: {{output: projected_value, value: '10 / $entry'}}\n        on_error: {{handler: tail}}\n{TAIL}- id: counted\n  set: {{output: counted, value: 'count($step.loop)'}}\n"
    );
    source(&declarations, &body, "$step.counted")
}

struct Observed {
    value: SlotValue,
    failures: usize,
    named_writes: Vec<SlotValue>,
}

fn observe(yaml: &str, quantum: u64) -> TestResult<Observed> {
    let plan = vb_compile::compile_workflow(yaml.as_bytes())?;
    let parts = plan.to_parts();
    let fault = parts
        .nodes
        .iter()
        .find(|node| match node.kind {
            vb_core::CompiledNodeKind::EvalExpr { expr } => plan
                .expression(expr)
                .is_some_and(|program| program.ops.contains(&vb_core::ExprOp::Div)),
            _ => false,
        })
        .ok_or("division node")?;
    let named = fault.output.slot().ok_or("named result")?;
    let outcome = execute(yaml, quantum, None)?;
    try_assert_eq!((outcome.asks, outcome.waits), (0, 0))?;
    let failures = outcome
        .events
        .iter()
        .filter(|event| matches!(event, E::StepFailed { .. }))
        .count();
    let named_writes = outcome
        .events
        .iter()
        .filter_map(|event| match event {
            E::SlotWritten { slot, value, .. } if *slot == named => {
                Some(postcard::from_bytes::<SlotValue>(value))
            }
            _ => None,
        })
        .collect::<Result<Vec<_>, _>>()?;
    Ok(Observed {
        value: outcome.value,
        failures,
        named_writes,
    })
}

fn expected_writes(xs: &[i64]) -> TestResult<Vec<SlotValue>> {
    xs.iter()
        .filter(|x| **x != 0)
        .map(|&x| {
            Ok(SlotValue::I64(
                10_i64.checked_div(x).ok_or("invalid nonzero divisor")?,
            ))
        })
        .collect()
}

fn assert_matches_serial(xs: &[i64], at_once: u8) -> TestResult {
    let serial = observe(&loop_source(xs, None), 1)?;
    try_assert_eq!(serial.failures, xs.iter().filter(|x| **x == 0).count())?;
    try_assert_eq!(
        serial.value.clone(),
        SlotValue::I64(i64::try_from(xs.len())?)
    )?;
    try_assert_eq!(serial.named_writes.clone(), expected_writes(xs)?)?;
    for quantum in [1, 64] {
        let parallel = observe(&loop_source(xs, Some(at_once)), quantum)?;
        try_assert_eq!(parallel.value.clone(), serial.value.clone())?;
        try_assert_eq!(parallel.failures, serial.failures)?;
        try_assert_eq!(parallel.named_writes.clone(), serial.named_writes.clone())?;
    }
    Ok(())
}

#[test]
fn parallel_handled_failure_on_first_item_matches_serial() -> TestResult {
    assert_matches_serial(&[0, 1, 2], 2)?;
    assert_matches_serial(&[0, 1, 2], 3)
}

#[test]
fn parallel_handled_failure_on_middle_item_matches_serial() -> TestResult {
    assert_matches_serial(&[1, 0, 2], 2)?;
    assert_matches_serial(&[1, 0, 2], 3)
}

#[test]
fn parallel_handled_failure_on_last_item_matches_serial() -> TestResult {
    assert_matches_serial(&[1, 2, 0], 2)?;
    assert_matches_serial(&[1, 2, 0], 3)
}

#[test]
fn parallel_handled_failure_on_every_item_matches_serial() -> TestResult {
    assert_matches_serial(&[0], 2)?;
    assert_matches_serial(&[0, 0], 2)?;
    assert_matches_serial(&[0, 0, 0], 2)?;
    assert_matches_serial(&[0, 0, 0], 3)
}

#[test]
fn parallel_handled_failures_on_five_items_match_serial() -> TestResult {
    assert_matches_serial(&[1, 0, 2, 0, 5], 2)?;
    assert_matches_serial(&[1, 0, 2, 0, 5], 3)?;
    assert_matches_serial(&[0, 1, 0, 1, 0], 2)?;
    assert_matches_serial(&[0, 1, 0, 1, 0], 3)
}

#[test]
fn parallel_for_each_without_failures_still_matches_serial() -> TestResult {
    assert_matches_serial(&[1, 2, 3], 2)?;
    assert_matches_serial(&[1, 2, 3, 4, 5], 3)
}

#[test]
fn parallel_handled_failure_result_counts_every_item() -> TestResult {
    let outcome = observe(&loop_source(&[1, 0, 2], Some(2)), 64)?;
    try_assert_eq!(outcome.failures, 1)?;
    try_assert_eq!(outcome.value, SlotValue::I64(3))?;
    Ok(())
}

fn unhandled_loop_source(xs: &[i64], at_once: Option<u8>) -> String {
    let items = xs.iter().map(i64::to_string).collect::<Vec<_>>().join(", ");
    let declarations = format!("vars: {{xs: [{items}]}}\n");
    let lanes = at_once.map_or_else(String::new, |n| format!("    at_once: {n}\n"));
    let body = format!(
        "- id: loop\n  for_each:\n    variable: entry\n    input: $vars.xs\n{lanes}    steps:\n      - id: projected\n        set: {{output: projected_value, value: '10 / $entry'}}\n- id: counted\n  set: {{output: counted, value: 'count($step.loop)'}}\n"
    );
    source(&declarations, &body, "$step.counted")
}

#[test]
fn unhandled_parallel_failure_fails_the_group_like_serial() -> TestResult {
    for xs in [
        [1_i64, 0, 2].as_slice(),
        [0, 1, 2].as_slice(),
        [1, 2, 0].as_slice(),
    ] {
        let serial = execute(&unhandled_loop_source(xs, None), 1, None);
        ensure_failed(serial, "serial")?;
        for at_once in [2_u8, 3] {
            for quantum in [1, 64] {
                let parallel = execute(&unhandled_loop_source(xs, Some(at_once)), quantum, None);
                ensure_failed(parallel, "parallel")?;
            }
        }
    }
    Ok(())
}

fn ensure_failed(result: TestResult<Outcome>, label: &str) -> TestResult {
    match result {
        Err(_) => Ok(()),
        Ok(outcome) => {
            Err(format!("{label} run completed unexpectedly: {:?}", outcome.value).into())
        }
    }
}
