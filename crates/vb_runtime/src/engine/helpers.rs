#![forbid(unsafe_code)]

use vb_core::engine::{EngineSignal, record_requested_mark};
use vb_core::frame::RunFrame;
use vb_core::ids::StepIdx;
use vb_core::value::Taint;

use crate::engine::types::{RuntimeEngineError, RuntimeSignal};

pub fn mark_step_after_signal(
    run: &mut RunFrame,
    step: StepIdx,
    signal: &RuntimeSignal,
) -> Result<(), RuntimeEngineError> {
    let engine = engine_signal(signal)?;
    record_requested_mark(run, step, &engine).map_err(RuntimeEngineError::Core)
}

fn engine_signal(signal: &RuntimeSignal) -> Result<EngineSignal, RuntimeEngineError> {
    match signal {
        RuntimeSignal::Continue => Ok(EngineSignal::Continue),
        RuntimeSignal::Finished(value) => Ok(EngineSignal::Finished(*value, Taint::Clean)),
        RuntimeSignal::AwaitingAction(_) => Ok(EngineSignal::AwaitingAction),
        RuntimeSignal::StepBudgetExhausted => Ok(EngineSignal::StepBudgetExhausted),
        RuntimeSignal::AwaitingWait => Ok(EngineSignal::AwaitingWait),
        RuntimeSignal::AwaitingAsk => Ok(EngineSignal::AwaitingAsk),
        RuntimeSignal::UnknownEngineSignal { signal_debug } => {
            Err(RuntimeEngineError::UnknownEngineSignal {
                signal_debug: signal_debug.clone(),
            })
        }
    }
}
