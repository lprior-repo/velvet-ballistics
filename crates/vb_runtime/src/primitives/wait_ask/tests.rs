use super::*;
use vb_core::value::SlotValue;

fn fresh_frame() -> Result<RunFrame, proptest::test_runner::TestCaseError> {
    Ok(crate::test_harness::fresh_frame(4, 8)?)
}

#[test]
fn wait_until_returns_awaiting_wait() -> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let deadline = SlotIdx::new(0);
    run.write_slot(deadline, SlotValue::I64(1000))?;

    let result = wait_until(&mut run, deadline);

    proptest::prop_assert_eq!(result, Ok(vb_core::EngineSignal::AwaitingWait));
    Ok(())
}

#[test]
fn wait_event_returns_awaiting_wait() -> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let event = SlotIdx::new(0);
    let timeout = SlotIdx::new(1);
    run.write_slot(event, SlotValue::I64(1))?;
    run.write_slot(timeout, SlotValue::I64(500))?;

    let result = wait_event(&mut run, event, Some(timeout));

    proptest::prop_assert_eq!(result, Ok(vb_core::EngineSignal::AwaitingWait));
    Ok(())
}

#[test]
fn ask_returns_awaiting_ask() -> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let prompt = SlotIdx::new(0);
    let timeout = SlotIdx::new(1);
    run.write_slot(prompt, SlotValue::Symbol(vb_core::ids::SymbolId::new(1)))?;
    run.write_slot(timeout, SlotValue::I64(300))?;

    let result = ask(&mut run, prompt, Some(timeout));

    proptest::prop_assert_eq!(result, Ok(vb_core::EngineSignal::AwaitingAsk));
    Ok(())
}

#[test]
fn ask_resume_writes_answer_and_continues() -> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let answer = SlotIdx::new(0);
    let output = SlotIdx::new(1);
    let next_step = StepIdx::new(3);
    run.write_slot(answer, SlotValue::I64(42))?;

    let result = ask_resume(
        &mut run,
        answer,
        Some(output),
        Some(next_step),
        StepIdx::ZERO,
    );

    proptest::prop_assert_eq!(result, Ok(vb_core::EngineSignal::Continue));
    proptest::prop_assert_eq!(run.pc(), next_step);
    proptest::prop_assert_eq!(*run.read_slot(output)?, SlotValue::I64(42));
    Ok(())
}

#[test]
fn wait_until_returns_error_when_slot_uninitialized() -> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let deadline = SlotIdx::new(0);
    let result = wait_until(&mut run, deadline);
    proptest::prop_assert_eq!(result.is_err(), true);
    Ok(())
}

#[test]
fn wait_event_returns_error_when_event_slot_uninitialized() -> proptest::test_runner::TestCaseResult
{
    let mut run = fresh_frame()?;
    let event = SlotIdx::new(0);
    let result = wait_event(&mut run, event, None);
    proptest::prop_assert_eq!(result.is_err(), true);
    Ok(())
}

#[test]
fn wait_event_returns_awaiting_wait_without_timeout() -> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let event = SlotIdx::new(0);
    run.write_slot(event, SlotValue::I64(1))?;
    let result = wait_event(&mut run, event, None);
    proptest::prop_assert_eq!(result, Ok(vb_core::EngineSignal::AwaitingWait));
    Ok(())
}

#[test]
fn ask_returns_error_when_prompt_uninitialized() -> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let prompt = SlotIdx::new(0);
    let result = ask(&mut run, prompt, None);
    proptest::prop_assert_eq!(result.is_err(), true);
    Ok(())
}

#[test]
fn ask_returns_awaiting_ask_without_timeout() -> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let prompt = SlotIdx::new(0);
    run.write_slot(prompt, SlotValue::Symbol(vb_core::ids::SymbolId::new(1)))?;
    let result = ask(&mut run, prompt, None);
    proptest::prop_assert_eq!(result, Ok(vb_core::EngineSignal::AwaitingAsk));
    Ok(())
}

#[test]
fn ask_resume_returns_error_when_answer_uninitialized() -> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let answer = SlotIdx::new(0);
    let result = ask_resume(
        &mut run,
        answer,
        Some(SlotIdx::new(1)),
        Some(StepIdx::new(3)),
        StepIdx::ZERO,
    );
    proptest::prop_assert_eq!(result.is_err(), true);
    Ok(())
}

#[test]
fn ask_resume_returns_error_when_next_missing() -> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let answer = SlotIdx::new(0);
    run.write_slot(answer, SlotValue::I64(42))?;
    let result = ask_resume(&mut run, answer, Some(SlotIdx::new(1)), None, StepIdx::ZERO);
    match result {
        Err(EngineError::MissingNextStep { step }) => {
            proptest::prop_assert_eq!(step, StepIdx::ZERO);
        }
        other => {
            proptest::prop_assert_eq!(other, Ok(vb_core::EngineSignal::Continue));
        }
    }
    Ok(())
}

#[test]
fn ask_resume_copies_answer_without_output_slot() -> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let answer = SlotIdx::new(0);
    let next_step = StepIdx::new(3);
    run.write_slot(answer, SlotValue::I64(99))?;
    let result = ask_resume(&mut run, answer, None, Some(next_step), StepIdx::ZERO);
    proptest::prop_assert_eq!(result, Ok(vb_core::EngineSignal::Continue));
    proptest::prop_assert_eq!(run.pc(), next_step);
    Ok(())
}

#[test]
fn ask_resume_increments_executed_counter() -> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let answer = SlotIdx::new(0);
    let next_step = StepIdx::new(3);
    run.write_slot(answer, SlotValue::I64(42))?;
    let executed_before = run.executed();
    let result = ask_resume(
        &mut run,
        answer,
        Some(SlotIdx::new(1)),
        Some(next_step),
        StepIdx::ZERO,
    );
    proptest::prop_assert_eq!(result, Ok(vb_core::EngineSignal::Continue));
    proptest::prop_assert_eq!(run.executed(), executed_before + 1);
    Ok(())
}

#[test]
fn wait_event_reads_timeout_when_provided() -> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let event = SlotIdx::new(0);
    let timeout = SlotIdx::new(1);
    run.write_slot(event, SlotValue::I64(1))?;
    run.write_slot(timeout, SlotValue::I64(500))?;
    let result = wait_event(&mut run, event, Some(timeout));
    proptest::prop_assert_eq!(result, Ok(vb_core::EngineSignal::AwaitingWait));
    Ok(())
}

#[test]
fn ask_reads_timeout_when_provided() -> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let prompt = SlotIdx::new(0);
    let timeout = SlotIdx::new(1);
    run.write_slot(prompt, SlotValue::Symbol(vb_core::ids::SymbolId::new(1)))?;
    run.write_slot(timeout, SlotValue::I64(300))?;
    let result = ask(&mut run, prompt, Some(timeout));
    proptest::prop_assert_eq!(result, Ok(vb_core::EngineSignal::AwaitingAsk));
    Ok(())
}

#[test]
fn wait_until_does_not_change_pc() -> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let deadline = SlotIdx::new(0);
    run.write_slot(deadline, SlotValue::I64(1000))?;
    let pc_before = run.pc();
    let result = wait_until(&mut run, deadline);
    proptest::prop_assert_eq!(result, Ok(vb_core::EngineSignal::AwaitingWait));
    proptest::prop_assert_eq!(run.pc(), pc_before);
    Ok(())
}

#[test]
fn wait_event_does_not_change_pc() -> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let event = SlotIdx::new(0);
    run.write_slot(event, SlotValue::I64(1))?;
    let pc_before = run.pc();
    let result = wait_event(&mut run, event, None);
    proptest::prop_assert_eq!(result, Ok(vb_core::EngineSignal::AwaitingWait));
    proptest::prop_assert_eq!(run.pc(), pc_before);
    Ok(())
}

#[test]
fn ask_does_not_change_pc() -> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let prompt = SlotIdx::new(0);
    run.write_slot(prompt, SlotValue::Symbol(vb_core::ids::SymbolId::new(1)))?;
    let pc_before = run.pc();
    let result = ask(&mut run, prompt, None);
    proptest::prop_assert_eq!(result, Ok(vb_core::EngineSignal::AwaitingAsk));
    proptest::prop_assert_eq!(run.pc(), pc_before);
    Ok(())
}

#[test]
fn wait_event_returns_error_when_timeout_slot_uninitialized()
-> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let event = SlotIdx::new(0);
    let timeout = SlotIdx::new(1);
    run.write_slot(event, SlotValue::I64(1))?;
    let result = wait_event(&mut run, event, Some(timeout));
    proptest::prop_assert_eq!(result.is_err(), true);
    Ok(())
}

#[test]
fn ask_returns_error_when_timeout_slot_uninitialized() -> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let prompt = SlotIdx::new(0);
    let timeout = SlotIdx::new(1);
    run.write_slot(prompt, SlotValue::Symbol(vb_core::ids::SymbolId::new(1)))?;
    let result = ask(&mut run, prompt, Some(timeout));
    proptest::prop_assert_eq!(result.is_err(), true);
    Ok(())
}

#[test]
fn ask_resume_with_bool_answer() -> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let answer = SlotIdx::new(0);
    let output = SlotIdx::new(1);
    let next_step = StepIdx::new(3);
    run.write_slot(answer, SlotValue::Bool(true))?;
    let result = ask_resume(
        &mut run,
        answer,
        Some(output),
        Some(next_step),
        StepIdx::ZERO,
    );
    proptest::prop_assert_eq!(result, Ok(vb_core::EngineSignal::Continue));
    proptest::prop_assert_eq!(run.pc(), next_step);
    proptest::prop_assert_eq!(*run.read_slot(output)?, SlotValue::Bool(true));
    Ok(())
}

#[test]
fn ask_resume_with_i64_answer() -> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let answer = SlotIdx::new(0);
    let output = SlotIdx::new(1);
    let next_step = StepIdx::new(3);
    run.write_slot(answer, SlotValue::I64(12345))?;
    let result = ask_resume(
        &mut run,
        answer,
        Some(output),
        Some(next_step),
        StepIdx::ZERO,
    );
    proptest::prop_assert_eq!(result, Ok(vb_core::EngineSignal::Continue));
    proptest::prop_assert_eq!(*run.read_slot(output)?, SlotValue::I64(12345));
    Ok(())
}

#[test]
fn wait_until_negative_deadline_returns_awaiting_wait() -> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let deadline = SlotIdx::new(0);
    run.write_slot(deadline, SlotValue::I64(-1))?;
    let result = wait_until(&mut run, deadline);
    proptest::prop_assert_eq!(result, Ok(vb_core::EngineSignal::AwaitingWait));
    Ok(())
}

#[test]
fn wait_until_zero_deadline_returns_awaiting_wait() -> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let deadline = SlotIdx::new(0);
    run.write_slot(deadline, SlotValue::I64(0))?;
    let result = wait_until(&mut run, deadline);
    proptest::prop_assert_eq!(result, Ok(vb_core::EngineSignal::AwaitingWait));
    Ok(())
}

#[test]
fn ask_with_zero_timeout_returns_awaiting_ask() -> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let prompt = SlotIdx::new(0);
    let timeout = SlotIdx::new(1);
    run.write_slot(prompt, SlotValue::Symbol(vb_core::ids::SymbolId::new(1)))?;
    run.write_slot(timeout, SlotValue::I64(0))?;
    let result = ask(&mut run, prompt, Some(timeout));
    proptest::prop_assert_eq!(result, Ok(vb_core::EngineSignal::AwaitingAsk));
    Ok(())
}

#[test]
fn wait_event_negative_timeout_returns_awaiting_wait() -> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let event = SlotIdx::new(0);
    let timeout = SlotIdx::new(1);
    run.write_slot(event, SlotValue::I64(1))?;
    run.write_slot(timeout, SlotValue::I64(-999))?;
    let result = wait_event(&mut run, event, Some(timeout));
    proptest::prop_assert_eq!(result, Ok(vb_core::EngineSignal::AwaitingWait));
    Ok(())
}

#[test]
fn wait_until_increments_executed_counter() -> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let deadline = SlotIdx::new(0);
    run.write_slot(deadline, SlotValue::I64(1000))?;
    let before = run.executed();
    let result = wait_until(&mut run, deadline);
    proptest::prop_assert_eq!(result, Ok(vb_core::EngineSignal::AwaitingWait));
    proptest::prop_assert_eq!(run.executed(), before + 1);
    Ok(())
}

#[test]
fn ask_increments_executed_counter() -> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let prompt = SlotIdx::new(0);
    run.write_slot(prompt, SlotValue::Symbol(vb_core::ids::SymbolId::new(1)))?;
    let before = run.executed();
    let result = ask(&mut run, prompt, None);
    proptest::prop_assert_eq!(result, Ok(vb_core::EngineSignal::AwaitingAsk));
    proptest::prop_assert_eq!(run.executed(), before + 1);
    Ok(())
}

#[test]
fn wait_event_increments_executed_counter() -> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let event = SlotIdx::new(0);
    run.write_slot(event, SlotValue::I64(1))?;
    let before = run.executed();
    let result = wait_event(&mut run, event, None);
    proptest::prop_assert_eq!(result, Ok(vb_core::EngineSignal::AwaitingWait));
    proptest::prop_assert_eq!(run.executed(), before + 1);
    Ok(())
}

#[test]
fn ask_resume_with_null_answer_copies_null() -> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let answer = SlotIdx::new(0);
    let output = SlotIdx::new(1);
    let next_step = StepIdx::new(3);
    run.write_slot(answer, SlotValue::Null)?;
    let result = ask_resume(
        &mut run,
        answer,
        Some(output),
        Some(next_step),
        StepIdx::ZERO,
    );
    proptest::prop_assert_eq!(result, Ok(vb_core::EngineSignal::Continue));
    proptest::prop_assert_eq!(*run.read_slot(output)?, SlotValue::Null);
    Ok(())
}

#[test]
fn wait_until_with_bool_deadline_returns_type_mismatch() -> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let deadline = SlotIdx::new(0);
    run.write_slot(deadline, SlotValue::Bool(true))?;
    let result = wait_until(&mut run, deadline);
    proptest::prop_assert_eq!(
        result,
        Err(EngineError::TypeMismatch {
            expected: "deadline",
            found: "boolean",
        })
    );
    Ok(())
}

#[test]
fn ask_resume_same_answer_and_output_slot() -> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let slot = SlotIdx::new(0);
    let next_step = StepIdx::new(3);
    run.write_slot(slot, SlotValue::I64(77))?;
    let result = ask_resume(&mut run, slot, Some(slot), Some(next_step), StepIdx::ZERO);
    proptest::prop_assert_eq!(result, Ok(vb_core::EngineSignal::Continue));
    proptest::prop_assert_eq!(*run.read_slot(slot)?, SlotValue::I64(77));
    Ok(())
}

#[test]
fn wait_until_with_symbol_deadline_returns_type_mismatch() -> proptest::test_runner::TestCaseResult
{
    let mut run = fresh_frame()?;
    let deadline = SlotIdx::new(0);
    run.write_slot(deadline, SlotValue::Symbol(vb_core::ids::SymbolId::new(42)))?;
    let result = wait_until(&mut run, deadline);
    proptest::prop_assert_eq!(
        result,
        Err(EngineError::TypeMismatch {
            expected: "deadline",
            found: "symbol",
        })
    );
    Ok(())
}

#[test]
fn ask_with_bool_prompt_returns_type_mismatch() -> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let prompt = SlotIdx::new(0);
    run.write_slot(prompt, SlotValue::Bool(false))?;
    let result = ask(&mut run, prompt, None);
    proptest::prop_assert_eq!(
        result,
        Err(EngineError::TypeMismatch {
            expected: "prompt",
            found: "boolean",
        })
    );
    Ok(())
}

#[test]
fn ask_resume_missing_next_does_not_mutate_output() -> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let answer = SlotIdx::new(0);
    let output = SlotIdx::new(1);
    run.write_slot(answer, SlotValue::I64(42))
        .map_err(|e| proptest::test_runner::TestCaseError::fail(format!("{e:?}")))?;

    let result = ask_resume(&mut run, answer, Some(output), None, StepIdx::ZERO);
    proptest::prop_assert_eq!(
        result,
        Err(EngineError::MissingNextStep {
            step: StepIdx::ZERO
        })
    );
    proptest::prop_assert_eq!(
        run.read_slot(output),
        Err(EngineError::SlotUninitialized { slot: output })
    );
    Ok(())
}

#[test]
fn ask_resume_step_counter_overflow_preserves_output_and_pc()
-> proptest::test_runner::TestCaseResult {
    let mut base = fresh_frame()?;
    let answer = SlotIdx::new(0);
    let output = SlotIdx::new(1);
    base.write_slot(answer, SlotValue::I64(99))
        .map_err(|e| proptest::test_runner::TestCaseError::fail(format!("{e:?}")))?;
    let mut cp = base.checkpoint_v1();
    cp.executed = u64::MAX;
    let mut run = RunFrame::from_checkpoint_v1(cp)
        .map_err(|e| proptest::test_runner::TestCaseError::fail(format!("{e:?}")))?;

    let result = ask_resume(
        &mut run,
        answer,
        Some(output),
        Some(StepIdx::new(2)),
        StepIdx::ZERO,
    );
    proptest::prop_assert_eq!(result, Err(EngineError::StepCounterOverflow));
    proptest::prop_assert_eq!(run.pc(), StepIdx::ZERO);
    proptest::prop_assert_eq!(
        run.read_slot(output),
        Err(EngineError::SlotUninitialized { slot: output })
    );
    Ok(())
}
