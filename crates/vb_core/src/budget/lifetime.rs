#![forbid(unsafe_code)]

use crate::budget::AggregateResourceBudget;
use serde::{Deserialize, Serialize};
use thiserror::Error;

#[path = "lifetime_kernel.rs"]
mod lifetime_kernel;
use lifetime_kernel::{Deadline, deadline, is_over};

#[cfg(test)]
#[path = "tests/lifetime_boundary.rs"]
mod lifetime_boundary;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "LifetimeBudgetWire", into = "LifetimeBudgetWire")]
pub struct RunLifetimeBudget {
    started_millis: u64,
    limit_millis: u64,
    deadline_millis: u64,
}

#[derive(Serialize, Deserialize)]
pub(crate) struct LifetimeBudgetWire {
    pub(crate) started_millis: u64,
    pub(crate) limit_millis: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
#[non_exhaustive]
pub enum LifetimeBudgetError {
    #[error("run lifetime limit overflow: {max_run_time_seconds} seconds")]
    LimitOverflow { max_run_time_seconds: u64 },
    #[error("run lifetime deadline overflow: start {started_millis} + limit {limit_millis} millis")]
    DeadlineOverflow {
        started_millis: u64,
        limit_millis: u64,
    },
    #[error("run lifetime expired: now {now_millis} > deadline {deadline_millis}")]
    Expired {
        now_millis: u64,
        deadline_millis: u64,
    },
}

impl RunLifetimeBudget {
    pub fn try_new(
        started_millis: u64,
        max_run_time_seconds: u64,
    ) -> Result<Self, LifetimeBudgetError> {
        match deadline(started_millis, max_run_time_seconds) {
            Deadline::At {
                limit_millis,
                deadline,
            } => Ok(Self {
                started_millis,
                limit_millis,
                deadline_millis: deadline,
            }),
            Deadline::LimitTooLarge => Err(LifetimeBudgetError::LimitOverflow {
                max_run_time_seconds,
            }),
            Deadline::TooLate(limit_millis) => Err(LifetimeBudgetError::DeadlineOverflow {
                started_millis,
                limit_millis,
            }),
        }
    }

    pub fn from_budget(
        started_millis: u64,
        budget: &AggregateResourceBudget,
    ) -> Result<Self, LifetimeBudgetError> {
        Self::try_new(started_millis, budget.max_run_time_seconds)
    }

    fn from_parts(started_millis: u64, limit_millis: u64) -> Result<Self, LifetimeBudgetError> {
        let deadline_millis = started_millis.checked_add(limit_millis).ok_or(
            LifetimeBudgetError::DeadlineOverflow {
                started_millis,
                limit_millis,
            },
        )?;
        Ok(Self {
            started_millis,
            limit_millis,
            deadline_millis,
        })
    }

    #[must_use]
    pub const fn is_expired(&self, now_millis: u64) -> bool {
        is_over(now_millis, self.deadline_millis)
    }

    pub fn check(&self, now_millis: u64) -> Result<(), LifetimeBudgetError> {
        if self.is_expired(now_millis) {
            return Err(LifetimeBudgetError::Expired {
                now_millis,
                deadline_millis: self.deadline_millis,
            });
        }
        Ok(())
    }
}

impl TryFrom<LifetimeBudgetWire> for RunLifetimeBudget {
    type Error = LifetimeBudgetError;

    fn try_from(wire: LifetimeBudgetWire) -> Result<Self, Self::Error> {
        Self::from_parts(wire.started_millis, wire.limit_millis)
    }
}

impl From<RunLifetimeBudget> for LifetimeBudgetWire {
    fn from(budget: RunLifetimeBudget) -> Self {
        Self {
            started_millis: budget.started_millis,
            limit_millis: budget.limit_millis,
        }
    }
}
