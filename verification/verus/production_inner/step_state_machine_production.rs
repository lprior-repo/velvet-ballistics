//      use crate::value::* in production signals.rs:4-6 are not
//      in production signals.rs:84 is rejected by Verus as
//      signals.rs:15 has it private). The spec-side
//      contract on step_budget_remaining (signals.rs:62-65)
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

// `--no-lifetime`. The spec file mirrors the constant at limits.rs:94
// `crates/vb_core/src/engine/signals.rs:67-75`. The discriminant set
#[derive(Clone)]
pub enum EngineSignal {
    // Production: `EngineSignal::Continue` (signals.rs:101-102).
    Continue,
    // Production: `EngineSignal::Finished(SlotValue, Taint)` (signals.rs:103-104).
    Finished,
    // Production: `EngineSignal::StepBudgetExhausted` (signals.rs:105-106).
    StepBudgetExhausted,
    // Production: `EngineSignal::AwaitingAction` (signals.rs:107-108).
    AwaitingAction,
    // Production: `EngineSignal::ActionFailureUnhandled` (signals.rs:109-110).
    ActionFailureUnhandled,
    // Production: `EngineSignal::AwaitingWait` (signals.rs:111-112).
    AwaitingWait,
    // Production: `EngineSignal::AwaitingAsk` (signals.rs:113-114).
    AwaitingAsk,
}

// `crates/vb_core/src/engine/signals.rs:8-10`. Field name `remaining`
#[derive(Clone)]
pub struct StepBudget {
    // Production: `StepBudget::remaining: u64` (signals.rs:15). Private
    pub remaining: u64,
}

// Mirror of `StepBudget::MAX` at `signals.rs:19-22`.
#[verifier::external]
pub fn step_budget_max() -> StepBudget {
    StepBudget { remaining: 10_000 }
}

// Mirror of `StepBudget::new(value: u64) -> Self` at `signals.rs:26-35`.
#[verifier::external]
pub fn step_budget_new(value: u64) -> StepBudget {
    let clamped = if value > 10_000 {
        10_000
    } else {
        value
    };
    StepBudget { remaining: clamped }
}

// Mirror of `StepBudget::remaining(&self) -> u64` at `signals.rs:62-65`.
#[verifier::external]
pub fn step_budget_remaining(budget: &StepBudget) -> u64 {
    budget.remaining
}

// at `signals.rs:50-60`.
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

// `signals.rs:80-94`. Opaque — uses `std::env::var` which Verus does
#[verifier::external]
pub fn step_budget_from_env() -> Result<StepBudget, SpecEngineError> {
    let default = StepBudget { remaining: 10_000 };
    Ok(default)
}

// `mark_step_after_signal` at `crates/vb_core/src/engine/step.rs:96-108`.
// `ActionFailureUnhandled` (signals.rs:109-110) and `Finished`
// (signals.rs:103-104) regardless of payload.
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

// in `signals.rs:100-115`:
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
