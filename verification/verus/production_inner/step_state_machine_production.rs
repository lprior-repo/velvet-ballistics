//      `use crate::value::*` in `crates/vb_core/src/engine/signals.rs:5` is not
//      in production `crates/vb_core/src/engine/signals.rs:84` is rejected by Verus as
//      `crates/vb_core/src/engine/signals.rs:9` has it private). The spec-side
//      contract on step_budget_remaining (`crates/vb_core/src/engine/signals.rs:40-43`)
// DRIFT POLICY: This file MUST be regenerated from
// `crates/vb_core/src/engine/signals.rs:1-130` and
#![forbid(unsafe_code)]
#![allow(dead_code)]
#![allow(non_snake_case)]

use vstd::prelude::*;

verus! {

// `crates/vb_core/src/value/slot.rs:13-22`. Only the variants referenced by
#[derive(Clone)]
pub enum SpecSlotValue {
    Null,
    Bool(bool),
    I64(i64),
    Object,
    List,
    Other,
}

// `crates/vb_core/src/value/taint.rs:16-22`.
#[derive(Clone, Copy)]
pub enum SpecTaint {
    Clean,
    DerivedFromSecret,
    Secret,
    Random,
    TimeDependent,
}

// ::BudgetParse { reason }` from `crates/vb_core/src/errors.rs:302` and
#[derive(Clone)]
pub enum SpecEngineError {
    StepCounterOverflow,
    BudgetParse { reason: &'static str },
}

// `--no-lifetime`. The spec file mirrors the constant at `crates/vb_core/src/limits.rs:43`
// `crates/vb_core/src/engine/signals.rs:67-75`. The discriminant set
#[derive(Clone)]
pub enum EngineSignal {
    // Production: `EngineSignal::Continue` (`crates/vb_core/src/engine/signals.rs:68`).
    Continue,
    // Production: `EngineSignal::Finished(SlotValue, Taint)` (`crates/vb_core/src/engine/signals.rs:69`).
    Finished,
    // Production: `EngineSignal::StepBudgetExhausted` (`crates/vb_core/src/engine/signals.rs:70`).
    StepBudgetExhausted,
    // Production: `EngineSignal::AwaitingAction` (`crates/vb_core/src/engine/signals.rs:71`).
    AwaitingAction,
    // Production: `EngineSignal::ActionFailureUnhandled` (`crates/vb_core/src/engine/signals.rs:72`).
    ActionFailureUnhandled,
    // Production: `EngineSignal::AwaitingWait` (`crates/vb_core/src/engine/signals.rs:73`).
    AwaitingWait,
    // Production: `EngineSignal::AwaitingAsk` (`crates/vb_core/src/engine/signals.rs:74`).
    AwaitingAsk,
}

// `crates/vb_core/src/engine/signals.rs:8-10`. Field name `remaining`
#[derive(Clone)]
pub struct StepBudget {
    // Production: `StepBudget::remaining: u64` (`crates/vb_core/src/engine/signals.rs:9`). Private
    pub remaining: u64,
}

// Mirror of `StepBudget::MAX` at `crates/vb_core/src/engine/signals.rs:13-15`.
#[verifier::external]
pub fn step_budget_max() -> StepBudget {
    StepBudget { remaining: 10_000 }
}

// Mirror of `StepBudget::new(value: u64) -> Self` at `crates/vb_core/src/engine/signals.rs:17-26`.
#[verifier::external]
pub fn step_budget_new(value: u64) -> StepBudget {
    let clamped = if value > 10_000 {
        10_000
    } else {
        value
    };
    StepBudget { remaining: clamped }
}

// Mirror of `StepBudget::remaining(&self) -> u64` at `crates/vb_core/src/engine/signals.rs:40-43`.
#[verifier::external]
pub fn step_budget_remaining(budget: &StepBudget) -> u64 {
    budget.remaining
}

// at `crates/vb_core/src/engine/signals.rs:28-38`.
#[verifier::external]
pub fn step_budget_try_take(budget: &mut StepBudget) -> Result<bool, SpecEngineError> {
    if budget.remaining > 10_000 {
        return Err(SpecEngineError::StepCounterOverflow);
    }
    if budget.remaining == 0 {
        Ok(false)
    } else {
        budget.remaining = budget.remaining.saturating_sub(1);
        Ok(true)
    }
}

// `crates/vb_core/src/engine/signals.rs:49-62`. Opaque — uses `std::env::var` which Verus does
#[verifier::external]
pub fn step_budget_from_env() -> Result<StepBudget, SpecEngineError> {
    let default = StepBudget { remaining: 10_000 };
    Ok(default)
}

// `mark_step_after_signal` at `crates/vb_core/src/engine/step.rs:96-108`.
// `ActionFailureUnhandled` (`crates/vb_core/src/engine/signals.rs:72`) and `Finished`
// (`crates/vb_core/src/engine/signals.rs:69`) regardless of payload.
#[verifier::external]
pub fn spec_mark_step_after_signal(signal: &EngineSignal) -> SpecStepStateMirror {
    match signal {
        EngineSignal::AwaitingWait => SpecStepStateMirror::Waiting,
        EngineSignal::AwaitingAsk => SpecStepStateMirror::Asking,
        EngineSignal::AwaitingAction => SpecStepStateMirror::Running,
        EngineSignal::StepBudgetExhausted => SpecStepStateMirror::Running,
        EngineSignal::ActionFailureUnhandled => SpecStepStateMirror::Failed,
        EngineSignal::Continue => SpecStepStateMirror::Succeeded,
        EngineSignal::Finished => SpecStepStateMirror::Succeeded,
    }
}

// `crates/vb_core/src/proof_kernels/step_state.rs:3-12` (8 variants, same order); its
#[derive(Clone, Copy)]
pub enum SpecStepStateMirror {
    Pending,
    Running,
    Waiting,
    Asking,
    Succeeded,
    Failed,
    Cancelled,
    Skipped,
}

// in `crates/vb_core/src/engine/signals.rs:67-75`:
#[verifier::external]
pub fn engine_signal_discriminant(signal: &EngineSignal) -> u8 {
    match signal {
        EngineSignal::Continue => 0,
        EngineSignal::Finished => 1,
        EngineSignal::StepBudgetExhausted => 2,
        EngineSignal::AwaitingAction => 3,
        EngineSignal::ActionFailureUnhandled => 4,
        EngineSignal::AwaitingWait => 5,
        EngineSignal::AwaitingAsk => 6,
    }
}

}
