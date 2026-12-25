use super::{ActionReplayTracker, ActionScheduleEvidence, RecoveryError, RecoveryResult};
use crate::retry_timer::RetryTimerV1;
#[path = "retry_identity_kernel.rs"]
mod retry_identity_kernel;

use vb_core::{ActionId, ActionTicket, SlotIdx, StepIdx, WorkflowDigest};

fn identity(
    ticket: &ActionTicket,
    input: SlotIdx,
    output: SlotIdx,
) -> retry_identity_kernel::Identity {
    retry_identity_kernel::Identity {
        run: ticket.run.get(),
        incarnation: ticket.run_attempt,
        capacity: ticket.capacity,
        sequence: ticket.seq.get(),
        key: ticket.idempotency_key,
        input: input.get(),
        output: output.get(),
    }
}

impl ActionReplayTracker {
    pub(crate) fn observe_new_invocation(
        &mut self,
        prefix: &[crate::JournalEvent],
        event: &crate::JournalEvent,
        plan: Option<&vb_core::CompiledWorkflow>,
    ) {
        let (Some(plan), crate::JournalEvent::ActionScheduledTicket { ticket, .. }) = (plan, event)
        else {
            return;
        };
        let key = (ticket.action, ticket.step);
        let Some(old) = self.scheduled_tickets.get(&key) else {
            return;
        };
        if self.is_settled(key, old.ticket)
            && continues_schedule(old, prefix.last(), event)
            && dispatches(plan, *ticket, old)
            && crossed_loop(prefix, plan, old.ticket)
        {
            self.completed.remove(&key);
            self.failed.remove(&key);
            self.completed_envelopes.remove(&key);
            self.scheduled_tickets.remove(&key);
        }
    }

    /// The last invocation of this step is over: it completed, or it failed with
    /// no retry outstanding.
    fn is_settled(&self, key: (ActionId, StepIdx), old: ActionTicket) -> bool {
        if self.failed.contains(&key) {
            !self.completed.contains(&key) && !self.retry_attempts.contains_key(&key)
        } else {
            self.completed_envelopes
                .get(&key)
                .is_some_and(|end| end.ticket == old)
        }
    }

    pub(crate) fn authorize_retry(&mut self, timer: &RetryTimerV1) -> RecoveryResult<()> {
        timer.validate().map_err(|_| invalid(timer.failed_ticket))?;
        let ticket = timer.failed_ticket;
        let key = (ticket.action, ticket.step);
        if !self.failed.contains(&key)
            || self.completed.contains(&key)
            || self
                .scheduled_tickets
                .get(&key)
                .is_none_or(|old| old.ticket != ticket)
        {
            return Err(invalid(ticket));
        }
        let std::collections::hash_map::Entry::Vacant(grant) = self.retry_attempts.entry(key)
        else {
            return Err(invalid(ticket));
        };
        grant.insert(timer.next_attempt);
        Ok(())
    }

    pub(crate) fn consume_retry(
        &mut self,
        ticket: ActionTicket,
        input: SlotIdx,
        output: SlotIdx,
        abi: WorkflowDigest,
    ) -> RecoveryResult<()> {
        let key = (ticket.action, ticket.step);
        let Some(next) = self.retry_attempts.get(&key).copied() else {
            return Ok(());
        };
        let old = self
            .scheduled_tickets
            .get(&key)
            .ok_or_else(|| invalid(ticket))?;
        if !retry_identity_kernel::accepts(
            self.failed.contains(&key),
            self.completed.contains(&key),
            ticket.attempt,
            next,
            identity(&ticket, input, output),
            identity(&old.ticket, old.input, old.output),
            old.action_abi_digest == abi,
        ) || !vb_core::action::action_ticket_has_valid_key(ticket)
        {
            return Err(invalid(ticket));
        }
        self.retry_attempts.remove(&key);
        self.failed.remove(&key);
        self.scheduled_tickets.remove(&key);
        Ok(())
    }
}

/// The next pass of a loop schedules the same step again with a later sequence
/// number, starting from the attempt the step had already reached.
fn continues_schedule(
    old: &ActionScheduleEvidence,
    previous: Option<&crate::JournalEvent>,
    event: &crate::JournalEvent,
) -> bool {
    let (
        Some(crate::JournalEvent::StepStarted {
            run,
            step,
            attempt,
            seq: start,
        }),
        crate::JournalEvent::ActionScheduledTicket {
            run: scheduled_run,
            seq,
            ticket,
            input,
            output,
            action_abi_digest,
        },
    ) = (previous, event)
    else {
        return false;
    };
    *scheduled_run == *run
        && ticket.run == *run
        && ticket.step == *step
        && start.get().checked_add(1) == Some(seq.get())
        && ticket.run_attempt == *attempt
        && ticket.run_attempt == old.ticket.run_attempt
        && ticket.run == old.ticket.run
        && ticket.attempt == old.ticket.attempt.max(1)
        && ticket.capacity == old.ticket.capacity
        && ticket.seq > old.ticket.seq
        && old.input == *input
        && old.output == *output
        && old.action_abi_digest == *action_abi_digest
}

fn dispatches(
    plan: &vb_core::CompiledWorkflow,
    ticket: ActionTicket,
    old: &ActionScheduleEvidence,
) -> bool {
    vb_core::action::action_ticket_has_valid_key(ticket)
        && plan.node(ticket.step).is_some_and(|node| {
            node.output.slot() == Some(old.output)
                && matches!(node.kind, vb_core::CompiledNodeKind::Do { action, input }
                    if action == ticket.action && input == old.input)
        })
}

/// Whether a loop around the step went back to its body since the step's last
/// invocation ended.
fn crossed_loop(
    history: &[crate::JournalEvent],
    plan: &vb_core::CompiledWorkflow,
    previous: ActionTicket,
) -> bool {
    use crate::JournalEvent as E;
    let mut crossed = false;
    let mut next_start = None;
    for event in history.iter().rev() {
        match event {
            E::ActionCompletedEnvelope { ticket, .. } if ticket.step == previous.step => {
                return crossed && *ticket == previous;
            }
            E::ActionFailedEvent { step, attempt, .. } if *step == previous.step => {
                return crossed && *attempt == previous.attempt;
            }
            E::StepStarted { step, attempt, .. } => next_start = Some((*step, *attempt)),
            E::StepSucceeded { step, .. } => {
                if let Some(region) = plan.loop_region(*step) {
                    crossed |= next_start == Some((region.body(), previous.run_attempt))
                        && region.body() <= previous.step
                        && previous.step < region.control();
                }
            }
            _ => {}
        }
    }
    false
}

fn invalid(ticket: ActionTicket) -> RecoveryError {
    RecoveryError::ReplayDivergence {
        step: ticket.step,
        detail: "invalid durable retry authority".into(),
    }
}
