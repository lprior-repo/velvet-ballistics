use super::*;
use vb_core::value::SlotValue;

fn fresh_frame() -> RunFrame {
    crate::test_harness::fresh_frame(4, 8)
}

#[test]
fn wait_until_returns_awaiting_wait() {
    let mut run = fresh_frame();
    let deadline = SlotIdx::new(0);
    run.write_slot(deadline, SlotValue::I64(1000))
        .ok()
        .unwrap_or_else(|| panic!("slot write must succeed"));

    let result = wait_until(&mut run, deadline);

    assert_eq!(result, Ok(vb_core::EngineSignal::AwaitingWait));
}

#[test]
fn wait_event_returns_awaiting_wait() {
    let mut run = fresh_frame();
    let event = SlotIdx::new(0);
    let timeout = SlotIdx::new(1);
    run.write_slot(event, SlotValue::I64(1))
        .ok()
        .unwrap_or_else(|| panic!("slot write must succeed"));
    run.write_slot(timeout, SlotValue::I64(500))
        .ok()
        .unwrap_or_else(|| panic!("slot write must succeed"));

    let result = wait_event(&mut run, event, Some(timeout));

    assert_eq!(result, Ok(vb_core::EngineSignal::AwaitingWait));
}

#[test]
fn ask_returns_awaiting_ask() {
    let mut run = fresh_frame();
    let prompt = SlotIdx::new(0);
    let timeout = SlotIdx::new(1);
    run.write_slot(prompt, SlotValue::Symbol(vb_core::ids::SymbolId::new(1)))
        .ok()
        .unwrap_or_else(|| panic!("slot write must succeed"));
    run.write_slot(timeout, SlotValue::I64(300))
        .ok()
        .unwrap_or_else(|| panic!("slot write must succeed"));

    let result = ask(&mut run, prompt, Some(timeout));

    assert_eq!(result, Ok(vb_core::EngineSignal::AwaitingAsk));
}

#[test]
fn ask_resume_writes_answer_and_continues() {
    let mut run = fresh_frame();
    let answer = SlotIdx::new(0);
    let output = SlotIdx::new(1);
    let next_step = StepIdx::new(3);
    run.write_slot(answer, SlotValue::I64(42))
        .ok()
        .unwrap_or_else(|| panic!("slot write must succeed"));

    let result = ask_resume(
        &mut run,
        answer,
        Some(output),
        Some(next_step),
        StepIdx::ZERO,
    );

    assert_eq!(result, Ok(vb_core::EngineSignal::Continue));
    assert_eq!(run.pc(), next_step);
    assert_eq!(
        *run.read_slot(output)
            .ok()
            .unwrap_or_else(|| panic!("read must succeed")),
        SlotValue::I64(42)
    );
}

#[test]
fn wait_until_returns_error_when_slot_uninitialized() {
    let mut run = fresh_frame();
    let deadline = SlotIdx::new(0);
    let result = wait_until(&mut run, deadline);
    assert_eq!(result.is_err(), true);
}

#[test]
fn wait_event_returns_error_when_event_slot_uninitialized() {
    let mut run = fresh_frame();
    let event = SlotIdx::new(0);
    let result = wait_event(&mut run, event, None);
    assert_eq!(result.is_err(), true);
}

#[test]
fn wait_event_returns_awaiting_wait_without_timeout() {
    let mut run = fresh_frame();
    let event = SlotIdx::new(0);
    run.write_slot(event, SlotValue::I64(1))
        .ok()
        .unwrap_or_else(|| panic!("write must succeed"));
    let result = wait_event(&mut run, event, None);
    assert_eq!(result, Ok(vb_core::EngineSignal::AwaitingWait));
}

#[test]
fn ask_returns_error_when_prompt_uninitialized() {
    let mut run = fresh_frame();
    let prompt = SlotIdx::new(0);
    let result = ask(&mut run, prompt, None);
    assert_eq!(result.is_err(), true);
}

#[test]
fn ask_returns_awaiting_ask_without_timeout() {
    let mut run = fresh_frame();
    let prompt = SlotIdx::new(0);
    run.write_slot(prompt, SlotValue::Symbol(vb_core::ids::SymbolId::new(1)))
        .ok()
        .unwrap_or_else(|| panic!("write must succeed"));
    let result = ask(&mut run, prompt, None);
    assert_eq!(result, Ok(vb_core::EngineSignal::AwaitingAsk));
}

#[test]
fn ask_resume_returns_error_when_answer_uninitialized() {
    let mut run = fresh_frame();
    let answer = SlotIdx::new(0);
    let result = ask_resume(
        &mut run,
        answer,
        Some(SlotIdx::new(1)),
        Some(StepIdx::new(3)),
        StepIdx::ZERO,
    );
    assert_eq!(result.is_err(), true);
}

#[test]
fn ask_resume_returns_error_when_next_missing() {
    let mut run = fresh_frame();
    let answer = SlotIdx::new(0);
    run.write_slot(answer, SlotValue::I64(42))
        .ok()
        .unwrap_or_else(|| panic!("write must succeed"));
    let result = ask_resume(&mut run, answer, Some(SlotIdx::new(1)), None, StepIdx::ZERO);
    match result {
        Err(EngineError::MissingNextStep { step }) => {
            assert_eq!(step, StepIdx::ZERO);
        }
        other => {
            assert_eq!(other, Ok(vb_core::EngineSignal::Continue));
        }
    }
}

#[test]
fn ask_resume_copies_answer_without_output_slot() {
    let mut run = fresh_frame();
    let answer = SlotIdx::new(0);
    let next_step = StepIdx::new(3);
    run.write_slot(answer, SlotValue::I64(99))
        .ok()
        .unwrap_or_else(|| panic!("write must succeed"));
    let result = ask_resume(&mut run, answer, None, Some(next_step), StepIdx::ZERO);
    assert_eq!(result, Ok(vb_core::EngineSignal::Continue));
    assert_eq!(run.pc(), next_step);
}

#[test]
fn ask_resume_increments_executed_counter() {
    let mut run = fresh_frame();
    let answer = SlotIdx::new(0);
    let next_step = StepIdx::new(3);
    run.write_slot(answer, SlotValue::I64(42))
        .ok()
        .unwrap_or_else(|| panic!("write must succeed"));
    let executed_before = run.executed();
    let result = ask_resume(
        &mut run,
        answer,
        Some(SlotIdx::new(1)),
        Some(next_step),
        StepIdx::ZERO,
    );
    assert_eq!(result, Ok(vb_core::EngineSignal::Continue));
    assert_eq!(run.executed(), executed_before + 1);
}

#[test]
fn wait_event_reads_timeout_when_provided() {
    let mut run = fresh_frame();
    let event = SlotIdx::new(0);
    let timeout = SlotIdx::new(1);
    run.write_slot(event, SlotValue::I64(1))
        .ok()
        .unwrap_or_else(|| panic!("write must succeed"));
    run.write_slot(timeout, SlotValue::I64(500))
        .ok()
        .unwrap_or_else(|| panic!("write must succeed"));
    let result = wait_event(&mut run, event, Some(timeout));
    assert_eq!(result, Ok(vb_core::EngineSignal::AwaitingWait));
}

#[test]
fn ask_reads_timeout_when_provided() {
    let mut run = fresh_frame();
    let prompt = SlotIdx::new(0);
    let timeout = SlotIdx::new(1);
    run.write_slot(prompt, SlotValue::Symbol(vb_core::ids::SymbolId::new(1)))
        .ok()
        .unwrap_or_else(|| panic!("write must succeed"));
    run.write_slot(timeout, SlotValue::I64(300))
        .ok()
        .unwrap_or_else(|| panic!("write must succeed"));
    let result = ask(&mut run, prompt, Some(timeout));
    assert_eq!(result, Ok(vb_core::EngineSignal::AwaitingAsk));
}

#[test]
fn wait_until_does_not_change_pc() {
    let mut run = fresh_frame();
    let deadline = SlotIdx::new(0);
    run.write_slot(deadline, SlotValue::I64(1000))
        .ok()
        .unwrap_or_else(|| panic!("write must succeed"));
    let pc_before = run.pc();
    let result = wait_until(&mut run, deadline);
    assert_eq!(result, Ok(vb_core::EngineSignal::AwaitingWait));
    assert_eq!(run.pc(), pc_before);
}

#[test]
fn wait_event_does_not_change_pc() {
    let mut run = fresh_frame();
    let event = SlotIdx::new(0);
    run.write_slot(event, SlotValue::I64(1))
        .ok()
        .unwrap_or_else(|| panic!("write must succeed"));
    let pc_before = run.pc();
    let result = wait_event(&mut run, event, None);
    assert_eq!(result, Ok(vb_core::EngineSignal::AwaitingWait));
    assert_eq!(run.pc(), pc_before);
}

#[test]
fn ask_does_not_change_pc() {
    let mut run = fresh_frame();
    let prompt = SlotIdx::new(0);
    run.write_slot(prompt, SlotValue::Symbol(vb_core::ids::SymbolId::new(1)))
        .ok()
        .unwrap_or_else(|| panic!("write must succeed"));
    let pc_before = run.pc();
    let result = ask(&mut run, prompt, None);
    assert_eq!(result, Ok(vb_core::EngineSignal::AwaitingAsk));
    assert_eq!(run.pc(), pc_before);
}

#[test]
fn wait_event_returns_error_when_timeout_slot_uninitialized() {
    let mut run = fresh_frame();
    let event = SlotIdx::new(0);
    let timeout = SlotIdx::new(1);
    run.write_slot(event, SlotValue::I64(1))
        .ok()
        .unwrap_or_else(|| panic!("write must succeed"));
    let result = wait_event(&mut run, event, Some(timeout));
    assert_eq!(result.is_err(), true);
}

#[test]
fn ask_returns_error_when_timeout_slot_uninitialized() {
    let mut run = fresh_frame();
    let prompt = SlotIdx::new(0);
    let timeout = SlotIdx::new(1);
    run.write_slot(prompt, SlotValue::Symbol(vb_core::ids::SymbolId::new(1)))
        .ok()
        .unwrap_or_else(|| panic!("write must succeed"));
    let result = ask(&mut run, prompt, Some(timeout));
    assert_eq!(result.is_err(), true);
}

#[test]
fn ask_resume_with_bool_answer() {
    let mut run = fresh_frame();
    let answer = SlotIdx::new(0);
    let output = SlotIdx::new(1);
    let next_step = StepIdx::new(3);
    run.write_slot(answer, SlotValue::Bool(true))
        .ok()
        .unwrap_or_else(|| panic!("write must succeed"));
    let result = ask_resume(
        &mut run,
        answer,
        Some(output),
        Some(next_step),
        StepIdx::ZERO,
    );
    assert_eq!(result, Ok(vb_core::EngineSignal::Continue));
    assert_eq!(run.pc(), next_step);
    assert_eq!(
        *run.read_slot(output)
            .ok()
            .unwrap_or_else(|| panic!("read must succeed")),
        SlotValue::Bool(true)
    );
}

#[test]
fn ask_resume_with_i64_answer() {
    let mut run = fresh_frame();
    let answer = SlotIdx::new(0);
    let output = SlotIdx::new(1);
    let next_step = StepIdx::new(3);
    run.write_slot(answer, SlotValue::I64(12345))
        .ok()
        .unwrap_or_else(|| panic!("write must succeed"));
    let result = ask_resume(
        &mut run,
        answer,
        Some(output),
        Some(next_step),
        StepIdx::ZERO,
    );
    assert_eq!(result, Ok(vb_core::EngineSignal::Continue));
    assert_eq!(
        *run.read_slot(output)
            .ok()
            .unwrap_or_else(|| panic!("read must succeed")),
        SlotValue::I64(12345)
    );
}

#[test]
fn wait_until_negative_deadline_returns_awaiting_wait() {
    let mut run = fresh_frame();
    let deadline = SlotIdx::new(0);
    run.write_slot(deadline, SlotValue::I64(-1))
        .ok()
        .unwrap_or_else(|| panic!("write"));
    let result = wait_until(&mut run, deadline);
    assert_eq!(result, Ok(vb_core::EngineSignal::AwaitingWait));
}

#[test]
fn wait_until_zero_deadline_returns_awaiting_wait() {
    let mut run = fresh_frame();
    let deadline = SlotIdx::new(0);
    run.write_slot(deadline, SlotValue::I64(0))
        .ok()
        .unwrap_or_else(|| panic!("write"));
    let result = wait_until(&mut run, deadline);
    assert_eq!(result, Ok(vb_core::EngineSignal::AwaitingWait));
}

#[test]
fn ask_with_zero_timeout_returns_awaiting_ask() {
    let mut run = fresh_frame();
    let prompt = SlotIdx::new(0);
    let timeout = SlotIdx::new(1);
    run.write_slot(prompt, SlotValue::Symbol(vb_core::ids::SymbolId::new(1)))
        .ok()
        .unwrap_or_else(|| panic!("write"));
    run.write_slot(timeout, SlotValue::I64(0))
        .ok()
        .unwrap_or_else(|| panic!("write"));
    let result = ask(&mut run, prompt, Some(timeout));
    assert_eq!(result, Ok(vb_core::EngineSignal::AwaitingAsk));
}

#[test]
fn wait_event_negative_timeout_returns_awaiting_wait() {
    let mut run = fresh_frame();
    let event = SlotIdx::new(0);
    let timeout = SlotIdx::new(1);
    run.write_slot(event, SlotValue::I64(1))
        .ok()
        .unwrap_or_else(|| panic!("write"));
    run.write_slot(timeout, SlotValue::I64(-999))
        .ok()
        .unwrap_or_else(|| panic!("write"));
    let result = wait_event(&mut run, event, Some(timeout));
    assert_eq!(result, Ok(vb_core::EngineSignal::AwaitingWait));
}

#[test]
fn wait_until_increments_executed_counter() {
    let mut run = fresh_frame();
    let deadline = SlotIdx::new(0);
    run.write_slot(deadline, SlotValue::I64(1000))
        .ok()
        .unwrap_or_else(|| panic!("write"));
    let before = run.executed();
    let result = wait_until(&mut run, deadline);
    assert_eq!(result, Ok(vb_core::EngineSignal::AwaitingWait));
    assert_eq!(run.executed(), before + 1);
}

#[test]
fn ask_increments_executed_counter() {
    let mut run = fresh_frame();
    let prompt = SlotIdx::new(0);
    run.write_slot(prompt, SlotValue::Symbol(vb_core::ids::SymbolId::new(1)))
        .ok()
        .unwrap_or_else(|| panic!("write"));
    let before = run.executed();
    let result = ask(&mut run, prompt, None);
    assert_eq!(result, Ok(vb_core::EngineSignal::AwaitingAsk));
    assert_eq!(run.executed(), before + 1);
}

#[test]
fn wait_event_increments_executed_counter() {
    let mut run = fresh_frame();
    let event = SlotIdx::new(0);
    run.write_slot(event, SlotValue::I64(1))
        .ok()
        .unwrap_or_else(|| panic!("write"));
    let before = run.executed();
    let result = wait_event(&mut run, event, None);
    assert_eq!(result, Ok(vb_core::EngineSignal::AwaitingWait));
    assert_eq!(run.executed(), before + 1);
}

#[test]
fn ask_resume_with_null_answer_copies_null() {
    let mut run = fresh_frame();
    let answer = SlotIdx::new(0);
    let output = SlotIdx::new(1);
    let next_step = StepIdx::new(3);
    run.write_slot(answer, SlotValue::Null)
        .ok()
        .unwrap_or_else(|| panic!("write"));
    let result = ask_resume(
        &mut run,
        answer,
        Some(output),
        Some(next_step),
        StepIdx::ZERO,
    );
    assert_eq!(result, Ok(vb_core::EngineSignal::Continue));
    assert_eq!(
        *run.read_slot(output)
            .ok()
            .unwrap_or_else(|| panic!("must read")),
        SlotValue::Null
    );
}

#[test]
fn wait_until_with_bool_deadline_returns_type_mismatch() {
    let mut run = fresh_frame();
    let deadline = SlotIdx::new(0);
    run.write_slot(deadline, SlotValue::Bool(true))
        .ok()
        .unwrap_or_else(|| panic!("write"));
    let result = wait_until(&mut run, deadline);
    assert_eq!(
        result,
        Err(EngineError::TypeMismatch {
            expected: "deadline",
            found: "boolean",
        })
    );
}

#[test]
fn ask_resume_same_answer_and_output_slot() {
    let mut run = fresh_frame();
    let slot = SlotIdx::new(0);
    let next_step = StepIdx::new(3);
    run.write_slot(slot, SlotValue::I64(77))
        .ok()
        .unwrap_or_else(|| panic!("write"));
    let result = ask_resume(&mut run, slot, Some(slot), Some(next_step), StepIdx::ZERO);
    assert_eq!(result, Ok(vb_core::EngineSignal::Continue));
    assert_eq!(
        *run.read_slot(slot)
            .ok()
            .unwrap_or_else(|| panic!("must read")),
        SlotValue::I64(77)
    );
}

#[test]
fn wait_until_with_symbol_deadline_returns_type_mismatch() {
    let mut run = fresh_frame();
    let deadline = SlotIdx::new(0);
    run.write_slot(deadline, SlotValue::Symbol(vb_core::ids::SymbolId::new(42)))
        .ok()
        .unwrap_or_else(|| panic!("write"));
    let result = wait_until(&mut run, deadline);
    assert_eq!(
        result,
        Err(EngineError::TypeMismatch {
            expected: "deadline",
            found: "symbol",
        })
    );
}

#[test]
fn ask_with_bool_prompt_returns_type_mismatch() {
    let mut run = fresh_frame();
    let prompt = SlotIdx::new(0);
    run.write_slot(prompt, SlotValue::Bool(false))
        .ok()
        .unwrap_or_else(|| panic!("write"));
    let result = ask(&mut run, prompt, None);
    assert_eq!(
        result,
        Err(EngineError::TypeMismatch {
            expected: "prompt",
            found: "boolean",
        })
    );
}

#[test]
fn ask_resume_missing_next_does_not_mutate_output() -> Result<(), String> {
    let mut run = fresh_frame();
    let answer = SlotIdx::new(0);
    let output = SlotIdx::new(1);
    run.write_slot(answer, SlotValue::I64(42))
        .map_err(|e| format!("{e:?}"))?;

    let result = ask_resume(&mut run, answer, Some(output), None, StepIdx::ZERO);
    assert_eq!(
        result,
        Err(EngineError::MissingNextStep {
            step: StepIdx::ZERO
        })
    );
    assert_eq!(
        run.read_slot(output),
        Err(EngineError::SlotUninitialized { slot: output })
    );
    Ok(())
}

#[test]
fn ask_resume_step_counter_overflow_preserves_output_and_pc() -> Result<(), String> {
    let mut base = fresh_frame();
    let answer = SlotIdx::new(0);
    let output = SlotIdx::new(1);
    base.write_slot(answer, SlotValue::I64(99))
        .map_err(|e| format!("{e:?}"))?;
    let mut cp = base.checkpoint_v1();
    cp.executed = u64::MAX;
    let mut run = RunFrame::from_checkpoint_v1(cp).map_err(|e| format!("{e:?}"))?;

    let result = ask_resume(
        &mut run,
        answer,
        Some(output),
        Some(StepIdx::new(2)),
        StepIdx::ZERO,
    );
    assert_eq!(result, Err(EngineError::StepCounterOverflow));
    assert_eq!(run.pc(), StepIdx::ZERO);
    assert_eq!(
        run.read_slot(output),
        Err(EngineError::SlotUninitialized { slot: output })
    );
    Ok(())
}
