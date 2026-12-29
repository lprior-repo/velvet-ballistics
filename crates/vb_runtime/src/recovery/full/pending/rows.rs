#![forbid(unsafe_code)]

use super::super::RecoveredPendingActionTicket;
use super::events::{PendingActionEventEffect, pending_action_event_effect};
use super::held_kernel::{self, Held, Row};
use super::validate::cannot_resume_error;
use crate::{RuntimeError, RuntimeResult};
use std::collections::BTreeMap;
use vb_core::CompiledWorkflow;
use vb_core::ids::{ActionId, RunId, StepIdx, WorkflowDigest};
use vb_storage::JournalEvent as E;
use vb_storage::recovery::RecoveredPendingAction;

/// The tickets that are out, one for each action of each step.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct PendingTickets(BTreeMap<(StepIdx, ActionId), Entry>);

#[derive(Debug, Clone, PartialEq, Eq)]
enum Entry {
    Out(RecoveredPendingActionTicket),
    /// The first wrong row of this action.
    Refused(RuntimeError),
}

impl PendingTickets {
    pub(crate) fn push(
        &mut self,
        row: &E,
        run: RunId,
        workflow: &CompiledWorkflow,
        expected_action_abi_digests: &[(ActionId, WorkflowDigest)],
    ) {
        let Some(key) = action_of(row) else {
            return;
        };
        let (step, action) = key;
        let of = RecoveredPendingAction { step, action };
        let effect =
            pending_action_event_effect(run, &of, row, workflow, expected_action_abi_digests);
        let before = self.0.get(&key);
        if let Some(row) = reading(before, &effect) {
            let now = held_kernel::after(held(before), row);
            self.settle(key, now, effect);
        }
    }

    fn settle(
        &mut self,
        key: (StepIdx, ActionId),
        now: Held,
        effect: RuntimeResult<PendingActionEventEffect>,
    ) {
        match (now, effect) {
            (Held::Nothing, _) => {
                self.0.remove(&key);
            }
            (Held::Ticket, Ok(PendingActionEventEffect::Scheduled(ticket))) => {
                self.0.insert(key, Entry::Out(ticket));
            }
            (Held::Ticket | Held::Refused, effect) => {
                let refusal = effect
                    .err()
                    .unwrap_or_else(|| cannot_resume_error("pending_actions"));
                self.refuse(key, refusal);
            }
        }
    }

    /// Nothing when a row was wrong.
    pub(crate) fn stored(&self) -> Option<Vec<RecoveredPendingActionTicket>> {
        let out = self.0.values().map(|entry| match entry {
            Entry::Out(ticket) => Some(*ticket),
            Entry::Refused(_) => None,
        });
        out.collect()
    }

    pub(crate) fn from_stored(tickets: Vec<RecoveredPendingActionTicket>) -> Self {
        let actions = tickets.into_iter().map(|out| {
            let ticket = out.ticket();
            ((ticket.step, ticket.action), Entry::Out(out))
        });
        Self(actions.collect())
    }

    fn refuse(&mut self, key: (StepIdx, ActionId), refusal: RuntimeError) {
        if !matches!(self.0.get(&key), Some(Entry::Refused(_))) {
            self.0.insert(key, Entry::Refused(refusal));
        }
    }

    /// The one ticket that the run waits for.
    pub(crate) fn pending(
        &self,
        pending: &[RecoveredPendingAction],
    ) -> RuntimeResult<Option<RecoveredPendingActionTicket>> {
        let Some((entry, rest)) = pending.split_first() else {
            return Ok(None);
        };
        if !rest.is_empty() {
            return Err(cannot_resume_error("pending_actions"));
        }
        match self.0.get(&(entry.step, entry.action)) {
            Some(Entry::Out(ticket)) => Ok(Some(*ticket)),
            Some(Entry::Refused(refusal)) => Err(refusal.clone()),
            None => Err(cannot_resume_error("pending_actions")),
        }
    }
}

/// What the row means for the ticket of its action, if anything.
fn reading(
    before: Option<&Entry>,
    effect: &RuntimeResult<PendingActionEventEffect>,
) -> Option<Row> {
    match effect {
        Err(_) => Some(Row::Invalid),
        Ok(PendingActionEventEffect::Scheduled(ticket)) => Some(Row::Scheduled {
            same: before == Some(&Entry::Out(*ticket)),
        }),
        Ok(PendingActionEventEffect::Resolved) => Some(Row::Resolved),
        Ok(PendingActionEventEffect::Irrelevant) => None,
    }
}

const fn held(entry: Option<&Entry>) -> Held {
    match entry {
        None => Held::Nothing,
        Some(Entry::Out(_)) => Held::Ticket,
        Some(Entry::Refused(_)) => Held::Refused,
    }
}

const fn action_of(row: &E) -> Option<(StepIdx, ActionId)> {
    match row {
        E::ActionScheduledTicket { ticket, .. }
        | E::ActionCompletedEnvelope { ticket, .. }
        | E::ActionAbandoned { ticket, .. } => Some((ticket.step, ticket.action)),
        E::ActionCompletedEvent { step, action, .. }
        | E::ActionFailedEvent { step, action, .. } => Some((*step, *action)),
        _ => None,
    }
}

/// Whether every ticket of the run was made for the actions that its artifact pins.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ActionAbiRows(RuntimeResult<()>);

impl Default for ActionAbiRows {
    fn default() -> Self {
        Self(Ok(()))
    }
}

impl ActionAbiRows {
    pub(crate) fn push(&mut self, row: &E, expected: &[(ActionId, WorkflowDigest)]) {
        if self.0.is_ok()
            && let E::ActionScheduledTicket {
                ticket,
                action_abi_digest,
                ..
            }
            | E::ActionCompletedEnvelope {
                ticket,
                action_abi_digest,
                ..
            } = row
        {
            self.0 = super::validate::validate_pending_action_abi(
                ticket.action,
                *action_abi_digest,
                expected,
            );
        }
    }

    pub(crate) fn verdict(&self) -> RuntimeResult<()> {
        self.0.clone()
    }
}

#[cfg(test)]
mod tests;
