#![forbid(unsafe_code)]

use super::helpers::{jump_to, preflight_slot_writes, require_next_step};
use vb_core::engine::suspension::{validate_ask_inputs, validate_numeric};
use vb_core::errors::EngineError;
use vb_core::frame::RunFrame;
use vb_core::ids::{SlotIdx, StepIdx};

pub fn wait_until(
    run: &mut RunFrame,
    deadline_slot: SlotIdx,
) -> Result<vb_core::EngineSignal, EngineError> {
    let deadline = *run.read_slot(deadline_slot)?;
    validate_numeric(deadline, "deadline")?;
    run.increment_executed()?;
    Ok(vb_core::EngineSignal::AwaitingWait)
}

pub fn wait_event(
    run: &mut RunFrame,
    event: SlotIdx,
    timeout_slot: Option<SlotIdx>,
) -> Result<vb_core::EngineSignal, EngineError> {
    let event_value = *run.read_slot(event)?;
    validate_numeric(event_value, "event")?;
    if let Some(timeout) = timeout_slot {
        let timeout_value = *run.read_slot(timeout)?;
        validate_numeric(timeout_value, "timeout")?;
    }
    run.increment_executed()?;
    Ok(vb_core::EngineSignal::AwaitingWait)
}

pub fn ask(
    run: &mut RunFrame,
    prompt: SlotIdx,
    timeout_slot: Option<SlotIdx>,
) -> Result<vb_core::EngineSignal, EngineError> {
    validate_ask_inputs(run, prompt, timeout_slot)?;
    run.increment_executed()?;
    Ok(vb_core::EngineSignal::AwaitingAsk)
}

pub fn ask_resume(
    run: &mut RunFrame,
    answer: SlotIdx,
    output: Option<SlotIdx>,
    next: Option<StepIdx>,
    step: StepIdx,
) -> Result<vb_core::EngineSignal, EngineError> {
    let answer_value = *run.read_slot(answer)?;
    let answer_taint = run.read_taint(answer)?;
    let target = require_next_step(run, next, step)?;
    let write_slots: &[SlotIdx] = match output {
        Some(ref out) => core::slice::from_ref(out),
        None => &[],
    };
    preflight_slot_writes(run, write_slots, target)?;
    if let Some(out) = output {
        run.write_slot_with_taint(out, answer_value, answer_taint)?;
    }
    jump_to(run, target)
}

#[cfg(test)]
mod tests;
