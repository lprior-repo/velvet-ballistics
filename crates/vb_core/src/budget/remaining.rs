#![forbid(unsafe_code)]

use super::AggregateResourceBudget;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RemainingBudget {
    limits: AggregateResourceBudget,
}

impl RemainingBudget {
    #[must_use]
    pub const fn from_budget(budget: &AggregateResourceBudget) -> Self {
        Self { limits: *budget }
    }

    #[must_use]
    pub const fn remaining_open_gates(&self) -> u32 {
        self.limits.max_open_gates
    }

    #[must_use]
    pub const fn remaining_journal_bytes_total(&self) -> u64 {
        self.limits.max_journal_bytes_total
    }

    #[must_use]
    pub const fn remaining_cost_units(&self) -> u64 {
        self.limits.max_cost_units
    }
}
