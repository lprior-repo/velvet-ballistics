#![cfg(kani)]
#![forbid(unsafe_code)]

use crate::engine::{RuntimeSignal, runtime_from_core};
use vb_core::{EngineSignal, SlotValue, Taint};

// The driver acts on runtime signals. Check the conversion used by the
// dispatcher without constructing an entire workflow and engine.
#[kani::proof]
fn kani_drive_finished_signal_terminates_loop() {
    let value = match kani::any::<u8>() {
        0 => SlotValue::Bool(kani::any()),
        1 => SlotValue::I64(kani::any()),
        _ => SlotValue::Null,
    };
    let taint = match kani::any::<u8>() {
        0 => Taint::Clean,
        1 => Taint::DerivedFromSecret,
        _ => Taint::Secret,
    };
    assert!(
        matches!(runtime_from_core(EngineSignal::Finished(value,taint)),
        RuntimeSignal::Finished(actual) if actual == value)
    );
}

#[kani::proof]
fn kani_drive_budget_exhausted_signal_terminates_loop() {
    assert!(matches!(
        runtime_from_core(EngineSignal::StepBudgetExhausted),
        RuntimeSignal::StepBudgetExhausted
    ));
}

#[kani::proof]
fn kani_drive_continue_keeps_loop_running() {
    assert!(matches!(
        runtime_from_core(EngineSignal::Continue),
        RuntimeSignal::Continue
    ));
}
