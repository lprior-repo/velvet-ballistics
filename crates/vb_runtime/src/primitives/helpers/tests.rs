use super::*;
use vb_core::value_store::ValueStore;

fn ensure(condition: bool, message: impl Into<String>) -> Result<(), String> {
    if condition {
        Ok(())
    } else {
        Err(message.into())
    }
}

fn fresh_frame() -> Result<RunFrame, proptest::test_runner::TestCaseError> {
    Ok(crate::test_harness::fresh_frame(4, 8)?)
}

#[test]
fn expect_list_returns_list_id_for_list_value() -> Result<(), String> {
    let mut store = ValueStore::new();
    let items: Box<[SlotValue]> = vec![SlotValue::I64(1), SlotValue::I64(2)].into_boxed_slice();
    let id = store
        .insert_list(items)
        .map_err(|e| format!("insert_list failed: {e:?}"))?;
    let result =
        expect_list(SlotValue::List(id)).map_err(|e| format!("expect_list failed: {e:?}"))?;
    ensure(result == id, "expected list id to match")
}

#[test]
fn expect_list_returns_error_for_i64() -> Result<(), String> {
    let result = expect_list(SlotValue::I64(42));
    match result {
        Err(EngineError::TypeMismatch { expected, found }) => {
            ensure(
                expected == "list",
                format!("expected 'list', got '{expected}'"),
            )?;
            ensure(
                found == "number",
                format!("expected 'number', got '{found}'"),
            )
        }
        other => Err(format!("expected TypeMismatch, got {other:?}")),
    }
}

#[test]
fn expect_list_returns_error_for_bool() -> Result<(), String> {
    let result = expect_list(SlotValue::Bool(true));
    match result {
        Err(EngineError::TypeMismatch { expected, found }) => {
            ensure(
                expected == "list",
                format!("expected 'list', got '{expected}'"),
            )?;
            ensure(
                found == "boolean",
                format!("expected 'boolean', got '{found}'"),
            )
        }
        other => Err(format!("expected TypeMismatch, got {other:?}")),
    }
}

#[test]
fn expect_list_returns_error_for_null() -> Result<(), String> {
    let result = expect_list(SlotValue::Null);
    match result {
        Err(EngineError::TypeMismatch { expected, found }) => {
            ensure(
                expected == "list",
                format!("expected 'list', got '{expected}'"),
            )?;
            ensure(found == "null", format!("expected 'null', got '{found}'"))
        }
        other => Err(format!("expected TypeMismatch, got {other:?}")),
    }
}

#[test]
fn expect_list_returns_error_for_symbol() -> Result<(), String> {
    let result = expect_list(SlotValue::Symbol(vb_core::ids::SymbolId::new(1)));
    match result {
        Err(EngineError::TypeMismatch { expected, found }) => {
            ensure(
                expected == "list",
                format!("expected 'list', got '{expected}'"),
            )?;
            ensure(
                found == "symbol",
                format!("expected 'symbol', got '{found}'"),
            )
        }
        other => Err(format!("expected TypeMismatch, got {other:?}")),
    }
}

#[test]
fn expect_list_returns_error_for_f64() -> Result<(), String> {
    let f64_val = vb_core::value::FiniteF64::new(3.14).map_err(|e| format!("{e}"))?;
    let result = expect_list(SlotValue::F64(f64_val));
    match result {
        Err(EngineError::TypeMismatch { expected, found }) => {
            ensure(
                expected == "list",
                format!("expected 'list', got '{expected}'"),
            )?;
            ensure(
                found == "number",
                format!("expected 'number', got '{found}'"),
            )
        }
        other => Err(format!("expected TypeMismatch, got {other:?}")),
    }
}

#[test]
fn empty_list_produces_zero_length_slice() -> Result<(), String> {
    let list = empty_list();
    ensure(
        list.len() == 0,
        format!("expected empty, got len {}", list.len()),
    )
}

#[test]
fn empty_list_is_boxed_slice() -> Result<(), String> {
    let list = empty_list();
    ensure(list.is_empty(), "expected is_empty")
}

#[test]
fn jump_to_sets_pc_to_target() -> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let target = StepIdx::new(3);
    let signal = jump_to(&mut run, target).map_err(|e| {
        proptest::test_runner::TestCaseError::fail(format!("jump_to failed: {e:?}"))
    })?;
    ensure(
        signal == vb_core::EngineSignal::Continue,
        "expected Continue signal",
    )
    .map_err(proptest::test_runner::TestCaseError::fail)?;
    ensure(
        run.pc() == target,
        format!("expected pc={target:?}, got {:?}", run.pc()),
    )
    .map_err(proptest::test_runner::TestCaseError::fail)
}

#[test]
fn jump_to_increments_executed_counter() -> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let before = run.executed();
    jump_to(&mut run, StepIdx::new(1)).map_err(|e| {
        proptest::test_runner::TestCaseError::fail(format!("jump_to failed: {e:?}"))
    })?;
    ensure(
        run.executed() == before.saturating_add(1),
        format!(
            "expected {}, got {}",
            before.saturating_add(1),
            run.executed()
        ),
    )
    .map_err(proptest::test_runner::TestCaseError::fail)
}

#[test]
fn jump_to_returns_continue_signal() -> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let signal = jump_to(&mut run, StepIdx::new(1)).map_err(|e| {
        proptest::test_runner::TestCaseError::fail(format!("jump_to failed: {e:?}"))
    })?;
    ensure(
        matches!(signal, vb_core::EngineSignal::Continue),
        "expected Continue",
    )
    .map_err(proptest::test_runner::TestCaseError::fail)
}

#[test]
fn jump_to_next_with_valid_next_succeeds() -> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let next = StepIdx::new(2);
    let signal = jump_to_next(&mut run, Some(next), StepIdx::ZERO).map_err(|e| {
        proptest::test_runner::TestCaseError::fail(format!("jump_to_next failed: {e:?}"))
    })?;
    ensure(
        run.pc() == next,
        format!("expected pc={next:?}, got {:?}", run.pc()),
    )
    .map_err(proptest::test_runner::TestCaseError::fail)?;
    ensure(
        signal == vb_core::EngineSignal::Continue,
        "expected Continue signal",
    )
    .map_err(proptest::test_runner::TestCaseError::fail)
}

#[test]
fn jump_to_next_without_next_returns_error() -> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let result = jump_to_next(&mut run, None, StepIdx::ZERO);
    match result {
        Err(EngineError::MissingNextStep { step }) => ensure(
            step == StepIdx::ZERO,
            format!("expected ZERO, got {step:?}"),
        )
        .map_err(proptest::test_runner::TestCaseError::fail),
        other => Err(proptest::test_runner::TestCaseError::fail(format!(
            "expected MissingNextStep, got {other:?}"
        ))),
    }
}

#[test]
fn jump_to_next_increments_executed() -> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let before = run.executed();
    jump_to_next(&mut run, Some(StepIdx::new(1)), StepIdx::ZERO).map_err(|e| {
        proptest::test_runner::TestCaseError::fail(format!("jump_to_next failed: {e:?}"))
    })?;
    ensure(
        run.executed() == before.saturating_add(1),
        format!(
            "expected {}, got {}",
            before.saturating_add(1),
            run.executed()
        ),
    )
    .map_err(proptest::test_runner::TestCaseError::fail)
}

#[test]
fn jump_to_next_reports_correct_step_on_missing() -> proptest::test_runner::TestCaseResult {
    let step = StepIdx::new(7);
    let mut run = fresh_frame()?;
    let result = jump_to_next(&mut run, None, step);
    match result {
        Err(EngineError::MissingNextStep { step: s }) => {
            ensure(s == step, format!("expected step={step:?}, got {s:?}"))
                .map_err(proptest::test_runner::TestCaseError::fail)
        }
        other => Err(proptest::test_runner::TestCaseError::fail(format!(
            "expected MissingNextStep, got {other:?}"
        ))),
    }
}

#[test]
fn require_output_returns_slot_when_some() -> Result<(), String> {
    let slot = SlotIdx::new(3);
    let result = require_output(Some(slot), StepIdx::ZERO).map_err(|e| format!("{e:?}"))?;
    ensure(result == slot, format!("expected {slot:?}, got {result:?}"))
}

#[test]
fn require_output_returns_error_when_none() -> Result<(), String> {
    let step = StepIdx::new(5);
    let result = require_output(None, step);
    match result {
        Err(EngineError::MissingOutputSlot { step: s }) => {
            ensure(s == step, format!("expected step={step:?}, got {s:?}"))
        }
        other => Err(format!("expected MissingOutputSlot, got {other:?}")),
    }
}

#[test]
fn require_output_with_zero_step() -> Result<(), String> {
    let slot = SlotIdx::new(0);
    let result = require_output(Some(slot), StepIdx::ZERO).map_err(|e| format!("{e:?}"))?;
    ensure(result == slot, "slot should be returned for zero step")
}

#[test]
fn tc001_jump_to_body_succeeded_to_pending() -> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let body = StepIdx::new(1);
    run.mark_succeeded(body)
        .map_err(|e| proptest::test_runner::TestCaseError::fail(format!("{e:?}")))?;
    let before_exec = run.executed();
    let result = jump_to_body(&mut run, body).map_err(|e| {
        proptest::test_runner::TestCaseError::fail(format!("jump_to_body failed: {e:?}"))
    })?;
    ensure(
        result == vb_core::EngineSignal::Continue,
        "expected Continue signal",
    )
    .map_err(proptest::test_runner::TestCaseError::fail)?;
    ensure(
        run.pc() == body,
        format!("expected pc={body:?}, got {:?}", run.pc()),
    )
    .map_err(proptest::test_runner::TestCaseError::fail)?;
    ensure(
        run.executed() == before_exec.saturating_add(1),
        "executed should increment",
    )
    .map_err(proptest::test_runner::TestCaseError::fail)?;
    let state = run
        .step_state(body)
        .map_err(|e| proptest::test_runner::TestCaseError::fail(format!("{e:?}")))?;
    ensure(
        matches!(state, vb_core::frame::StepState::Pending),
        format!("expected Pending, got {state:?}"),
    )
    .map_err(proptest::test_runner::TestCaseError::fail)?;
    Ok(())
}

#[test]
fn tc002_jump_to_body_pending_idempotent() -> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let body = StepIdx::new(1);
    run.mark_pending(body)
        .map_err(|e| proptest::test_runner::TestCaseError::fail(format!("{e:?}")))?;
    let result = jump_to_body(&mut run, body).map_err(|e| {
        proptest::test_runner::TestCaseError::fail(format!("jump_to_body failed: {e:?}"))
    })?;
    ensure(
        result == vb_core::EngineSignal::Continue,
        "expected Continue",
    )
    .map_err(proptest::test_runner::TestCaseError::fail)?;
    let state = run
        .step_state(body)
        .map_err(|e| proptest::test_runner::TestCaseError::fail(format!("{e:?}")))?;
    ensure(
        matches!(state, vb_core::frame::StepState::Pending),
        format!("expected Pending, got {state:?}"),
    )
    .map_err(proptest::test_runner::TestCaseError::fail)
}

#[test]
fn tc003_jump_to_body_succeeded_also_idempotent() -> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let body = StepIdx::new(1);
    run.mark_succeeded(body)
        .map_err(|e| proptest::test_runner::TestCaseError::fail(format!("{e:?}")))?;
    let result = jump_to_body(&mut run, body).map_err(|e| {
        proptest::test_runner::TestCaseError::fail(format!("jump_to_body failed: {e:?}"))
    })?;
    ensure(
        result == vb_core::EngineSignal::Continue,
        "expected Continue",
    )
    .map_err(proptest::test_runner::TestCaseError::fail)?;
    let state = run
        .step_state(body)
        .map_err(|e| proptest::test_runner::TestCaseError::fail(format!("{e:?}")))?;
    ensure(
        matches!(state, vb_core::frame::StepState::Pending),
        format!("expected Pending (Succeeded→Pending), got {state:?}"),
    )
    .map_err(proptest::test_runner::TestCaseError::fail)
}

#[test]
fn tc004_jump_to_body_waiting_reentry_valid() -> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let body = StepIdx::new(1);
    run.mark_running(body)
        .map_err(|e| proptest::test_runner::TestCaseError::fail(format!("{e:?}")))?;
    run.mark_waiting(body)
        .map_err(|e| proptest::test_runner::TestCaseError::fail(format!("{e:?}")))?;
    let result = jump_to_body(&mut run, body).map_err(|e| {
        proptest::test_runner::TestCaseError::fail(format!("jump_to_body failed: {e:?}"))
    })?;
    ensure(
        result == vb_core::EngineSignal::Continue,
        "expected Continue",
    )
    .map_err(proptest::test_runner::TestCaseError::fail)?;
    let state = run
        .step_state(body)
        .map_err(|e| proptest::test_runner::TestCaseError::fail(format!("{e:?}")))?;
    ensure(
        matches!(state, vb_core::frame::StepState::Waiting),
        format!("expected Waiting (unchanged), got {state:?}"),
    )
    .map_err(proptest::test_runner::TestCaseError::fail)
}

#[test]
fn tc005_jump_to_body_asking_reentry_valid() -> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let body = StepIdx::new(1);
    run.mark_running(body)
        .map_err(|e| proptest::test_runner::TestCaseError::fail(format!("{e:?}")))?;
    run.mark_asking(body)
        .map_err(|e| proptest::test_runner::TestCaseError::fail(format!("{e:?}")))?;
    let result = jump_to_body(&mut run, body).map_err(|e| {
        proptest::test_runner::TestCaseError::fail(format!("jump_to_body failed: {e:?}"))
    })?;
    ensure(
        result == vb_core::EngineSignal::Continue,
        "expected Continue",
    )
    .map_err(proptest::test_runner::TestCaseError::fail)?;
    let state = run
        .step_state(body)
        .map_err(|e| proptest::test_runner::TestCaseError::fail(format!("{e:?}")))?;
    ensure(
        matches!(state, vb_core::frame::StepState::Asking),
        format!("expected Asking (unchanged), got {state:?}"),
    )
    .map_err(proptest::test_runner::TestCaseError::fail)
}

fn frame_at_executed_max() -> Result<RunFrame, proptest::test_runner::TestCaseError> {
    let mut cp = fresh_frame()?.checkpoint_v1();
    cp.executed = u64::MAX;
    RunFrame::from_checkpoint_v1(cp)
        .map_err(|e| format!("restore failed: {e:?}"))
        .map_err(proptest::test_runner::TestCaseError::fail)
}

#[test]
fn jump_to_step_counter_overflow_preserves_pc() -> proptest::test_runner::TestCaseResult {
    let mut run = frame_at_executed_max()?;
    let before_pc = run.pc();
    let result = jump_to(&mut run, StepIdx::new(2));
    ensure(
        result == Err(EngineError::StepCounterOverflow),
        format!("expected StepCounterOverflow, got {result:?}"),
    )
    .map_err(proptest::test_runner::TestCaseError::fail)?;
    ensure(
        run.pc() == before_pc,
        format!(
            "pc mutated on overflow: expected {before_pc:?}, got {:?}",
            run.pc()
        ),
    )
    .map_err(proptest::test_runner::TestCaseError::fail)
}

#[test]
fn jump_to_body_step_counter_overflow_preserves_step_state_and_pc()
-> proptest::test_runner::TestCaseResult {
    let mut run = frame_at_executed_max()?;
    let body = StepIdx::new(1);
    run.mark_succeeded(body)
        .map_err(|e| format!("{e:?}"))
        .map_err(proptest::test_runner::TestCaseError::fail)?;
    let before_pc = run.pc();
    let result = jump_to_body(&mut run, body);
    ensure(
        result == Err(EngineError::StepCounterOverflow),
        format!("expected StepCounterOverflow, got {result:?}"),
    )
    .map_err(proptest::test_runner::TestCaseError::fail)?;
    ensure(
        run.pc() == before_pc,
        format!(
            "pc mutated on overflow: expected {before_pc:?}, got {:?}",
            run.pc()
        ),
    )
    .map_err(proptest::test_runner::TestCaseError::fail)?;
    let state = run
        .step_state(body)
        .map_err(|e| format!("{e:?}"))
        .map_err(proptest::test_runner::TestCaseError::fail)?;
    ensure(
        state == vb_core::frame::StepState::Succeeded,
        format!("expected Succeeded preserved, got {state:?}"),
    )
    .map_err(proptest::test_runner::TestCaseError::fail)
}
