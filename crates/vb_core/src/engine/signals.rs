#![forbid(unsafe_code)]

use crate::errors::EngineError;
use crate::limits::MAX_STEP_BUDGET;
use crate::value::{SlotValue, Taint};

#[derive(Debug, Clone)]
pub struct StepBudget {
    remaining: u64,
}

impl StepBudget {
    pub const MAX: Self = Self {
        remaining: MAX_STEP_BUDGET,
    };

    #[must_use]
    pub const fn new(value: u64) -> Self {
        Self {
            remaining: if value > MAX_STEP_BUDGET {
                MAX_STEP_BUDGET
            } else {
                value
            },
        }
    }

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

    #[must_use]
    pub const fn remaining(&self) -> u64 {
        self.remaining
    }

    const BENCH_LATENCY_BUDGET_US: &'static str = "VB_BENCH_LATENCY_BUDGET_US";

    const DEFAULT_BUDGET: u64 = MAX_STEP_BUDGET;

    pub fn from_env() -> Result<Self, EngineError> {
        match std::env::var(Self::BENCH_LATENCY_BUDGET_US) {
            Ok(raw) => {
                let parsed = raw.parse::<u64>().map_err(|_| EngineError::BudgetParse {
                    reason: "invalid u64 value",
                })?;
                Ok(Self::new(parsed))
            }
            Err(std::env::VarError::NotPresent) => Ok(Self::new(Self::DEFAULT_BUDGET)),
            Err(_) => Err(EngineError::BudgetParse {
                reason: "env var access error",
            }),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum EngineSignal {
    Continue,
    Finished(SlotValue, Taint),
    StepBudgetExhausted,
    AwaitingAction,
    ActionFailureUnhandled,
    AwaitingWait,
    AwaitingAsk,
}

#[cfg(test)]
mod tests;

#[cfg(kani)]
mod kani_overflow_guard {
    use super::StepBudget;
    use crate::errors::EngineError;
    use crate::limits::MAX_STEP_BUDGET;

    #[kani::proof]
    #[kani::unwind(4)]
    fn step_budget_overflow_guard() {
        let remaining: u64 = kani::any();
        kani::assume(remaining > MAX_STEP_BUDGET);
        let mut budget = StepBudget { remaining };
        let result = budget.try_take();
        match result {
            Err(EngineError::StepCounterOverflow) => {
                kani::assert(
                    budget.remaining() == remaining,
                    "remaining unchanged after overflow error",
                );
            }
            Err(_) => {
                kani::assert(
                    false,
                    "must return StepCounterOverflow when remaining > MAX",
                );
            }
            Ok(_) => {
                kani::assert(
                    false,
                    "must return StepCounterOverflow when remaining > MAX",
                );
            }
        }
    }

    #[kani::proof]
    #[kani::unwind(4)]
    fn step_budget_no_overflow_for_valid_range() {
        let remaining: u64 = kani::any();
        kani::assume(remaining <= MAX_STEP_BUDGET);
        let mut budget = StepBudget { remaining };
        let result = budget.try_take();
        match result {
            Err(EngineError::StepCounterOverflow) => {
                kani::assert(false, "should not overflow when remaining <= MAX");
            }
            Err(_) => {}
            Ok(_) => {}
        }
    }
}
