// DRIFT POLICY: This file MUST be regenerated from
// `crates/vb_core/src/engine/signals.rs:1-130` and
#![forbid(unsafe_code)]
#![allow(dead_code)]
#![allow(non_snake_case)]

use vstd::prelude::*;

verus! {

use crate::frame_marks::transition::StepState;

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

#[verifier::external]
pub fn spec_mark_step_after_signal(signal: &EngineSignal) -> StepState {
    match signal {
        EngineSignal::AwaitingWait => StepState::Waiting,
        EngineSignal::AwaitingAsk => StepState::Asking,
        EngineSignal::AwaitingAction | EngineSignal::StepBudgetExhausted => StepState::Running,
        EngineSignal::ActionFailureUnhandled => StepState::Failed,
        EngineSignal::Continue | EngineSignal::Finished => StepState::Succeeded,
    }
}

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

} // verus!
