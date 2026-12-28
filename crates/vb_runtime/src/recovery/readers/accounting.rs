#![forbid(unsafe_code)]

use super::RowReader;
use crate::shard::{Issued, issued_behind};
use crate::{RuntimeError, RuntimeResult};
use serde::{Deserialize, Serialize};
use vb_core::ids::{StepIdx, TenantId};
use vb_storage::JournalEvent as E;

/// The highest attempt of the action of each step.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct ActionAttempts(Vec<u16>);

impl ActionAttempts {
    pub(crate) fn of(&self, step_count: u16) -> Box<[u16]> {
        let mut attempts = crate::shard::helpers::new_action_attempts(step_count);
        for (slot, seen) in attempts.iter_mut().zip(&self.0) {
            *slot = *seen;
        }
        attempts
    }

    /// A new call can start below the one before it, so its ticket sets the count. Any other
    /// row of the call only raises it.
    fn saw(&mut self, step: StepIdx, attempt: u16, ceiling: u16) {
        let steps = step.as_usize().saturating_add(1);
        if attempt > 0 && self.0.len() < steps {
            self.0.resize(steps, 0);
        }
        if let Some(slot) = self.0.get_mut(step.as_usize()) {
            *slot = attempt.max((*slot).min(ceiling));
        }
    }
}

impl RowReader for ActionAttempts {
    fn push(&mut self, row: &E) {
        match row {
            E::ActionScheduled { step, attempt, .. }
            | E::ActionCompletedEvent { step, attempt, .. }
            | E::ActionFailedEvent { step, attempt, .. } => self.saw(*step, *attempt, u16::MAX),
            E::ActionScheduledTicket { ticket, .. } => {
                self.saw(ticket.step, ticket.attempt, ticket.attempt);
            }
            E::ActionCompletedEnvelope { ticket, .. } | E::ActionAbandoned { ticket, .. } => {
                self.saw(ticket.step, ticket.attempt, u16::MAX)
            }
            _ => {}
        }
    }
}

/// The bytes that the run has used of its journal. `None` when a row has no length.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct JournalBytes(Option<u64>);

impl Default for JournalBytes {
    fn default() -> Self {
        Self(Some(0))
    }
}

impl JournalBytes {
    pub(crate) fn total(self) -> RuntimeResult<u64> {
        self.0.ok_or(RuntimeError::EncodeFailed)
    }
}

impl RowReader for JournalBytes {
    fn push(&mut self, row: &E) {
        self.0 = self
            .0
            .zip(crate::journal::storage_event_bytes(row).ok())
            .and_then(|(total, bytes)| total.checked_add(bytes));
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct IssuedActions(Issued);

impl IssuedActions {
    pub(crate) const fn count(self) -> Issued {
        self.0
    }
}

impl RowReader for IssuedActions {
    fn push(&mut self, row: &E) {
        if let E::ActionScheduledTicket { ticket, .. } = row {
            self.0 = issued_behind(self.0, ticket);
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct RunTenant(Option<TenantId>);

impl RunTenant {
    pub(crate) const fn tenant(self) -> Option<TenantId> {
        self.0
    }
}

impl RowReader for RunTenant {
    fn push(&mut self, row: &E) {
        if let E::TenantAdmissionEvent { tenant, .. } = row {
            self.0 = Some(*tenant);
        }
    }
}

/// The highest fencing token in the rows of a run. Zero when there is none.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct HighestToken(u64);

impl HighestToken {
    pub(crate) const fn token(self) -> u64 {
        self.0
    }
}

impl RowReader for HighestToken {
    fn push(&mut self, row: &E) {
        if let E::ActionScheduledTicket { ticket, .. }
        | E::ActionCompletedEnvelope { ticket, .. }
        | E::ActionAbandoned { ticket, .. } = row
        {
            self.0 = self.0.max(ticket.fencing_token);
        }
    }
}
