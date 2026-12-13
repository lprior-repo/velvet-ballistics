//      (production at signals.rs:15). Verus's `external_type_specification`
//      signals.rs:84) is rejected by Verus 0.2026.05.05 (Rust 1.95.0)
// DRIFT POLICY: This file MUST be regenerated from
// `crates/vb_core/src/engine/signals.rs:1-130` whenever production changes.
#![forbid(unsafe_code)]
#![allow(dead_code)]
#![allow(non_snake_case)]

use vstd::prelude::*;

verus! {

#[derive(Clone)]
pub enum SlotValue {
    Null,
    Bool(bool),
    I64(i64),
}

#[derive(Clone, Copy)]
pub enum Taint {
    Clean,
    DerivedFromSecret,
    Secret,
}

#[derive(Clone)]
pub enum EngineError {
    StepCounterOverflow,
    BudgetParse { reason: &'static str },
}

// (production at `crates/vb_core/src/limits.rs:43 = 10_000`).
pub const MAX_STEP_BUDGET: u64 = 10_000;

// `crates/vb_core/src/engine/signals.rs:7-10`. Field name `remaining`
#[verifier::external]
#[derive(Debug, Clone)]
pub struct StepBudget {
    pub remaining: u64,
}

impl StepBudget {
    // Mirror of `StepBudget::MAX` at signals.rs:19-22.
    pub const MAX: Self = Self { remaining: MAX_STEP_BUDGET };

    // signals.rs:26-35. Verbatim body; the spec contract is attached
    #[verifier::external]
    pub const fn new(value: u64) -> Self {
        Self {
            remaining: if value > MAX_STEP_BUDGET {
                MAX_STEP_BUDGET
            } else {
                value
            },
        }
    }

    // at signals.rs:50-60. Verbatim body; spec contract attached via
    #[verifier::external]
    pub fn try_take(&mut self) -> Result<bool, EngineError> {
        if self.remaining > MAX_STEP_BUDGET {
            return Err(EngineError::StepCounterOverflow);
        }
        if self.remaining == 0 {
            Ok(false)
        } else {
            self.remaining = self.remaining.saturating_sub(1);
            Ok(true)
        }
    }

    // signals.rs:62-65. Verbatim body; marked external for the
    #[verifier::external]
    pub const fn remaining(&self) -> u64 {
        self.remaining
    }

    // Mirror of `StepBudget::BENCH_LATENCY_BUDGET_US` at signals.rs:69.
    const BENCH_LATENCY_BUDGET_US: &'static str = "VB_BENCH_LATENCY_BUDGET_US";

    // Mirror of `StepBudget::DEFAULT_BUDGET` at signals.rs:72.
    const DEFAULT_BUDGET: u64 = MAX_STEP_BUDGET;

    // at signals.rs:80-94. Body marked `#[verifier::external_body]`
    #[verifier::external_body]
    pub fn from_env() -> Result<Self, EngineError> {
        match std::env::var(Self::BENCH_LATENCY_BUDGET_US) {
            Ok(raw) => {
                let parsed = raw.parse::<u64>().map_err(
                    |_| EngineError::BudgetParse { reason: "invalid u64 value" },
                )?;
                Ok(Self::new(parsed))
            },
            Err(std::env::VarError::NotPresent) => Ok(Self::new(Self::DEFAULT_BUDGET)),
            Err(_) => Err(EngineError::BudgetParse { reason: "env var access error" }),
        }
    }
}

// Mirror of `EngineSignal` at `crates/vb_core/src/engine/signals.rs:66-75`.
#[derive(Clone)]
pub enum EngineSignal {
    Continue,
    Finished(SlotValue, Taint),
    StepBudgetExhausted,
    AwaitingAction,
    ActionFailureUnhandled,
    AwaitingWait,
    AwaitingAsk,
}

}
