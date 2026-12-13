#![forbid(unsafe_code)]

use super::AggregateResourceBudget;
use thiserror::Error;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BudgetExhaustionOutcome {
    Suspend,
    Fail,
}

#[derive(Debug, Error, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum RemainingBudgetError {
    #[error("open gates exhausted")]
    OpenGatesExhausted,
    #[error("signal subscriptions exhausted")]
    SignalSubscriptionsExhausted,
    #[error("incident emissions exhausted")]
    IncidentEmissionsExhausted,
    #[error("transitions exhausted")]
    TransitionsExhausted,
    #[error("journal bytes exhausted: requested {requested}, remaining {remaining}")]
    JournalBytesExhausted { requested: u64, remaining: u64 },
    #[error("value-store entries exhausted: requested {requested}, remaining {remaining}")]
    ValueStoreEntriesExhausted { requested: u64, remaining: u64 },
    #[error("cost units exhausted: requested {requested}, remaining {remaining}")]
    CostUnitsExhausted { requested: u64, remaining: u64 },
    #[error("release above admitted limit: {resource}")]
    ReleaseAboveLimit { resource: &'static str },
}

impl RemainingBudgetError {
    #[must_use]
    pub const fn outcome(&self) -> BudgetExhaustionOutcome {
        match self {
            Self::OpenGatesExhausted | Self::SignalSubscriptionsExhausted => {
                BudgetExhaustionOutcome::Suspend
            }
            _ => BudgetExhaustionOutcome::Fail,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RemainingBudget {
    limits: AggregateResourceBudget,
    remaining_open_gates: u32,
    remaining_signal_subscriptions: u32,
    remaining_incident_emissions: u64,
    remaining_transitions: u64,
    remaining_journal_bytes_total: u64,
    remaining_value_store_entries: u64,
    remaining_cost_units: u64,
}

impl RemainingBudget {
    #[must_use]
    pub const fn from_budget(budget: &AggregateResourceBudget) -> Self {
        Self {
            limits: *budget,
            remaining_open_gates: budget.max_open_gates,
            remaining_signal_subscriptions: budget.max_signal_subscriptions,
            remaining_incident_emissions: budget.max_incident_emissions,
            remaining_transitions: budget.max_transitions,
            remaining_journal_bytes_total: budget.max_journal_bytes_total,
            remaining_value_store_entries: budget.max_value_store_entries,
            remaining_cost_units: budget.max_cost_units,
        }
    }

    #[must_use]
    pub const fn limits(&self) -> AggregateResourceBudget {
        self.limits
    }

    #[must_use]
    pub const fn remaining_open_gates(&self) -> u32 {
        self.remaining_open_gates
    }

    #[must_use]
    pub const fn remaining_signal_subscriptions(&self) -> u32 {
        self.remaining_signal_subscriptions
    }

    #[must_use]
    pub const fn remaining_incident_emissions(&self) -> u64 {
        self.remaining_incident_emissions
    }

    #[must_use]
    pub const fn remaining_transitions(&self) -> u64 {
        self.remaining_transitions
    }

    #[must_use]
    pub const fn remaining_journal_bytes_total(&self) -> u64 {
        self.remaining_journal_bytes_total
    }

    #[must_use]
    pub const fn remaining_value_store_entries(&self) -> u64 {
        self.remaining_value_store_entries
    }

    #[must_use]
    pub const fn remaining_cost_units(&self) -> u64 {
        self.remaining_cost_units
    }

    pub fn try_open_gate(&mut self) -> Result<(), RemainingBudgetError> {
        match self.remaining_open_gates.checked_sub(1) {
            Some(next) => {
                self.remaining_open_gates = next;
                Ok(())
            }
            None => Err(RemainingBudgetError::OpenGatesExhausted),
        }
    }

    pub fn release_gate(&mut self) -> Result<(), RemainingBudgetError> {
        if self.remaining_open_gates >= self.limits.max_open_gates {
            return Err(RemainingBudgetError::ReleaseAboveLimit {
                resource: "max_open_gates",
            });
        }
        match self.remaining_open_gates.checked_add(1) {
            Some(next) => {
                self.remaining_open_gates = next;
                Ok(())
            }
            None => Err(RemainingBudgetError::ReleaseAboveLimit {
                resource: "max_open_gates",
            }),
        }
    }

    pub fn try_subscribe_signal(&mut self) -> Result<(), RemainingBudgetError> {
        match self.remaining_signal_subscriptions.checked_sub(1) {
            Some(next) => {
                self.remaining_signal_subscriptions = next;
                Ok(())
            }
            None => Err(RemainingBudgetError::SignalSubscriptionsExhausted),
        }
    }

    pub fn release_signal(&mut self) -> Result<(), RemainingBudgetError> {
        if self.remaining_signal_subscriptions >= self.limits.max_signal_subscriptions {
            return Err(RemainingBudgetError::ReleaseAboveLimit {
                resource: "max_signal_subscriptions",
            });
        }
        match self.remaining_signal_subscriptions.checked_add(1) {
            Some(next) => {
                self.remaining_signal_subscriptions = next;
                Ok(())
            }
            None => Err(RemainingBudgetError::ReleaseAboveLimit {
                resource: "max_signal_subscriptions",
            }),
        }
    }

    pub fn try_emit_incident(&mut self) -> Result<(), RemainingBudgetError> {
        match self.remaining_incident_emissions.checked_sub(1) {
            Some(next) => {
                self.remaining_incident_emissions = next;
                Ok(())
            }
            None => Err(RemainingBudgetError::IncidentEmissionsExhausted),
        }
    }

    pub fn try_consume_transition(&mut self) -> Result<(), RemainingBudgetError> {
        match self.remaining_transitions.checked_sub(1) {
            Some(next) => {
                self.remaining_transitions = next;
                Ok(())
            }
            None => Err(RemainingBudgetError::TransitionsExhausted),
        }
    }

    pub fn try_append_journal_bytes(&mut self, bytes: u64) -> Result<(), RemainingBudgetError> {
        match self.remaining_journal_bytes_total.checked_sub(bytes) {
            Some(next) => {
                self.remaining_journal_bytes_total = next;
                Ok(())
            }
            None => Err(RemainingBudgetError::JournalBytesExhausted {
                requested: bytes,
                remaining: self.remaining_journal_bytes_total,
            }),
        }
    }

    pub fn try_create_value_store_entries(
        &mut self,
        count: u64,
    ) -> Result<(), RemainingBudgetError> {
        match self.remaining_value_store_entries.checked_sub(count) {
            Some(next) => {
                self.remaining_value_store_entries = next;
                Ok(())
            }
            None => Err(RemainingBudgetError::ValueStoreEntriesExhausted {
                requested: count,
                remaining: self.remaining_value_store_entries,
            }),
        }
    }

    pub fn try_spend_cost_units(&mut self, units: u64) -> Result<(), RemainingBudgetError> {
        match self.remaining_cost_units.checked_sub(units) {
            Some(next) => {
                self.remaining_cost_units = next;
                Ok(())
            }
            None => Err(RemainingBudgetError::CostUnitsExhausted {
                requested: units,
                remaining: self.remaining_cost_units,
            }),
        }
    }
}
