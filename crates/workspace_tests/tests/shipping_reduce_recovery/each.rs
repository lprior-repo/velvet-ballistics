#![forbid(unsafe_code)]

use velvet_ballistics_workspace_tests::{ensure, try_assert_eq};

use proptest::prelude::*;
use vb_core::{SlotValue, Taint};
use vb_runtime::engine::{EvidenceCollector, RuntimeSignal};

use super::support::{
    TestResult, bind, compile, drive, finish_result, restore_frame, restore_store, slots,
};

const SUM_SOURCE: &str = r#"version: velvet-ballistics/v1
name: shipping_reduce_each_sum
when:
  manual: {}
inputs:
  items:
    is: list
    of: number
    max: 8
steps:
  - id: folded
    reduce:
      variable: total
      input: $input.items
      each: price
      initial: '0'
      steps:
        - id: add
          set:
            output: local_total
            value: "$total + $price"
  - id: done
    finish:
      result: "$steps.folded"
"#;

const NESTED_SOURCE: &str = r#"version: velvet-ballistics/v1
name: shipping_reduce_each_nested
when:
  manual: {}
inputs:
  items:
    is: list
    of: number
    max: 4
steps:
  - id: outer
    reduce:
      variable: outer_total
      input: $input.items
      each: outer_price
      initial: '0'
      steps:
        - id: inner
          reduce:
            variable: inner_total
            input: $input.items
            each: inner_price
            initial: '0'
            steps:
              - id: inner_add
                set:
                  output: inner_local
                  value: "$inner_total + $inner_price"
        - id: outer_add
          set:
            output: outer_local
            value: "$outer_total + $outer_price + $steps.inner"
  - id: done
    finish:
      result: "$steps.outer"
"#;

fn run(source: &str, values: &[i64], item_taints: &[Taint]) -> TestResult<(SlotValue, Taint)> {
    let workflow = compile(source)?;
    let values = values
        .iter()
        .copied()
        .map(SlotValue::I64)
        .collect::<Vec<_>>();
    let input = workflow
        .input_slots()
        .first()
        .ok_or("declared input slot missing")?
        .slot;
    let (mut frame, mut store, _) = bind(&workflow, input, &values, Taint::Clean, item_taints)?;
    let mut evidence = EvidenceCollector::new();
    let signal = drive(&workflow, &mut frame, &mut store, 512, &mut evidence)?;
    let result = match signal {
        RuntimeSignal::Finished(value) => value,
        other => return Err(format!("reduce.each did not finish: {other:?}").into()),
    };
    let result_taint = frame.read_taint(finish_result(&workflow)?)?;
    Ok((result, result_taint))
}

#[test]
fn reduce_each_sums_distinct_numbers() -> TestResult {
    try_assert_eq!(run(SUM_SOURCE, &[4, 9, -2], &[])?.0, SlotValue::I64(11))?;
    Ok(())
}

#[test]
fn reduce_each_empty_input_returns_initial() -> TestResult {
    try_assert_eq!(run(SUM_SOURCE, &[], &[])?.0, SlotValue::I64(0))?;
    Ok(())
}

#[test]
fn reduce_each_one_element_returns_that_element() -> TestResult {
    try_assert_eq!(run(SUM_SOURCE, &[37], &[])?.0, SlotValue::I64(37))?;
    Ok(())
}

#[test]
fn nested_outer_and_inner_reduce_each_scopes_execute() -> TestResult {
    try_assert_eq!(run(NESTED_SOURCE, &[2, 5], &[])?.0, SlotValue::I64(21))?;
    Ok(())
}

#[test]
fn reduce_each_secret_element_taints_accumulator_and_result() -> TestResult {
    let (result, taint) = run(SUM_SOURCE, &[4, 9], &[Taint::Secret, Taint::Clean])?;
    try_assert_eq!(result, SlotValue::I64(13))?;
    try_assert_eq!(taint, Taint::Secret)?;
    Ok(())
}

#[test]
fn reduce_each_recovers_mid_body_after_restart() -> TestResult {
    let workflow = compile(SUM_SOURCE)?;
    let values = [SlotValue::I64(4), SlotValue::I64(9), SlotValue::I64(-2)];
    let input = workflow
        .input_slots()
        .first()
        .ok_or("declared input slot missing")?
        .slot;
    let (mut frame, mut store, _) = bind(&workflow, input, &values, Taint::Clean, &[])?;
    ensure!(matches!(
        drive(
            &workflow,
            &mut frame,
            &mut store,
            1,
            &mut EvidenceCollector::new()
        )?,
        RuntimeSignal::StepBudgetExhausted
    ))?;
    let mut reopened = restore_frame(frame.checkpoint_v1())?;
    let mut reopened_store = restore_store(store.checkpoint_v1())?;
    ensure!(matches!(
        drive(
            &workflow,
            &mut reopened,
            &mut reopened_store,
            512,
            &mut EvidenceCollector::new()
        )?,
        RuntimeSignal::Finished(SlotValue::I64(11))
    ))?;
    try_assert_eq!(
        reopened.read_slot(finish_result(&workflow)?),
        Ok(&SlotValue::I64(11))
    )?;
    let (mut reference, mut reference_store, _) =
        bind(&workflow, input, &values, Taint::Clean, &[])?;
    ensure!(matches!(
        drive(
            &workflow,
            &mut reference,
            &mut reference_store,
            512,
            &mut EvidenceCollector::new()
        )?,
        RuntimeSignal::Finished(SlotValue::I64(11))
    ))?;
    try_assert_eq!(slots(&reopened)?, slots(&reference)?)?;
    try_assert_eq!(reopened.pc(), reference.pc())?;
    Ok(())
}

const HELPER_SOURCE: &str = r#"version: velvet-ballistics/v1
name: shipping_sum_helper
when: {manual: {}}
inputs:
  items: {is: list, of: number, max: 8}
steps:
  - id: summed
    set: {output: helper_total, value: "sum($input.items)"}
  - id: done
    finish: {result: "$steps.summed"}
"#;

proptest! {
    #[test]
    fn proptest_reduce_each_equals_sum(values in prop::collection::vec(-100_i64..=100, 0..=8)) {
        let expected = values.iter().copied().sum::<i64>();
        let (actual, taint) = run(SUM_SOURCE, &values, &[])
            .map_err(|error| TestCaseError::fail(error.to_string()))?;
        prop_assert_eq!(actual, SlotValue::I64(expected));
        prop_assert_eq!(taint, Taint::Clean);
        let helper = run(HELPER_SOURCE, &values, &[])
            .map_err(|error| TestCaseError::fail(error.to_string()))?;
        prop_assert_eq!(helper, (SlotValue::I64(expected), Taint::Clean));
    }
}

#[test]
fn inner_each_cannot_capture_an_enclosing_binding() -> TestResult {
    for binding in ["outer_total", "outer_price"] {
        let source = NESTED_SOURCE.replace("inner_price", binding);
        let errors = vb_compile::compile_workflow(source.as_bytes())
            .err()
            .ok_or("nested each shadowed an enclosing binding")?;
        ensure!(errors.0.iter().any(|error| matches!(error,
            vb_compile::CompileError::DuplicateOutputName { name } if name.as_ref() == binding
        )))?;
    }
    Ok(())
}

#[test]
fn inner_body_reads_both_items_and_preserves_late_secret() -> TestResult {
    let source = NESTED_SOURCE.replace(
        "$inner_total + $inner_price",
        "$inner_total + $inner_price * $outer_price",
    );
    // Outer sum plus the Cartesian product sum: 7 + 7².
    let (value, taint) = run(&source, &[2, 5], &[Taint::Clean, Taint::Secret])?;
    try_assert_eq!(value, SlotValue::I64(56))?;
    try_assert_eq!(taint, Taint::Secret)?;
    Ok(())
}

#[test]
fn restart_between_body_sets_keeps_second_item_and_secret() -> TestResult {
    let source = SUM_SOURCE
        .replace(
            "        - id: add",
            r#"        - id: double
          set:
            output: twice
            value: "$price + $price"
        - id: add"#,
        )
        .replace("$total + $price", "$total + $steps.double + $price");
    let workflow = compile(&source)?;
    let input = workflow.input_slots().first().ok_or("missing items")?.slot;
    let (mut frame, mut store, _) = bind(
        &workflow,
        input,
        &[SlotValue::I64(4), SlotValue::I64(9)],
        Taint::Clean,
        &[Taint::Clean, Taint::Secret],
    )?;
    // Copy, start, double, add, accumulator copy, next, double.
    let signal = drive(
        &workflow,
        &mut frame,
        &mut store,
        7,
        &mut EvidenceCollector::new(),
    )?;
    ensure!(matches!(signal, RuntimeSignal::StepBudgetExhausted))?;
    try_assert_eq!(frame.pc(), vb_core::StepIdx::new(3))?;
    let mut reopened = restore_frame(frame.checkpoint_v1())?;
    let mut reopened_store = restore_store(store.checkpoint_v1())?;
    let result = drive(
        &workflow,
        &mut reopened,
        &mut reopened_store,
        32,
        &mut EvidenceCollector::new(),
    )?;
    ensure!(matches!(
        result,
        RuntimeSignal::Finished(SlotValue::I64(39))
    ))?;
    try_assert_eq!(
        reopened.read_taint(finish_result(&workflow)?)?,
        Taint::Secret
    )?;
    Ok(())
}

#[path = "each/controls.rs"]
mod controls;
