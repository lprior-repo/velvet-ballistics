#![forbid(unsafe_code)]

use crate::errors::EngineError;
use crate::limits::MAX_STEP_BUDGET;

mod budget;
mod handler_chain;
mod lane_rearm;

pub use handler_chain::{ChainStep, chain_step};
pub use lane_rearm::{LaneRearm, lane_rearm};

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
            remaining: budget::capped(value, MAX_STEP_BUDGET),
        }
    }

    pub fn try_take(&mut self) -> Result<bool, EngineError> {
        budget::take(&mut self.remaining, MAX_STEP_BUDGET).ok_or(EngineError::StepCounterOverflow)
    }

    /// Spend up to `steps` more for work done inside the step already taken.
    pub fn charge(&mut self, steps: u64) {
        self.remaining = budget::after_work(self.remaining, steps);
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

include!("signals/outcome.rs");

#[cfg(test)]
mod tests;

#[cfg(test)]
#[path = "signals/lane_rearm_replay.rs"]
mod lane_rearm_replay;

#[cfg(kani)]
#[kani::proof]
fn step_budget_transition() {
    let n: u64 = kani::any();
    let mut raw = StepBudget { remaining: n };
    let result = raw.try_take();
    let allowed = n > 0 && n <= MAX_STEP_BUDGET;
    let correct = match result {
        Err(EngineError::StepCounterOverflow) => n > MAX_STEP_BUDGET,
        Ok(true) => allowed,
        Ok(false) => n == 0,
        _ => false,
    };
    kani::assert(correct, "step budget exact disposition");
    kani::assert(
        raw.remaining() == if allowed { n - 1 } else { n },
        "only a granted step consumes one unit",
    );
    kani::assert(
        StepBudget::new(n).remaining() == n.min(MAX_STEP_BUDGET),
        "step budget constructor clamps",
    );
    kani::cover!(n == 0 && raw.remaining() == 0, "empty budget refused");
    kani::cover!(
        n == MAX_STEP_BUDGET && raw.remaining() == MAX_STEP_BUDGET - 1,
        "maximum step admitted"
    );
    kani::cover!(
        n == u64::MAX && raw.remaining() == n,
        "invalid budget unchanged"
    );
}
