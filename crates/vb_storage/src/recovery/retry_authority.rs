use super::{ActionReplayTracker, RecoveryError, RecoveryResult};
use crate::retry_timer::RetryTimerV1;
#[path = "retry_identity_kernel.rs"]
mod retry_identity_kernel;

use vb_core::{ActionTicket, SlotIdx, WorkflowDigest};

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
    #[allow(dead_code)] // used by recovery summary replay; dead in some workspace_tests dst binaries
    pub(crate) fn observe_new_invocation(
        &mut self,
        prefix: &[crate::JournalEvent],
        event: &crate::JournalEvent,
        plan: Option<&vb_core::CompiledWorkflow>,
    ) {
        let Some(plan) = plan else { return };
        let previous = prefix.last();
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
            return;
        };
        let key = (ticket.action, ticket.step);
        let Some(old) = self.scheduled_tickets.get(&key) else {
            return;
        };
        if self.completed_envelopes.get(&key).is_some_and(|end| end.ticket == old.ticket)
            && !self.failed.contains(&key)
            && *scheduled_run == *run && ticket.run == *run && ticket.step == *step
            && start.get().checked_add(1) == Some(seq.get())
            && ticket.run_attempt == *attempt && ticket.run_attempt == old.ticket.run_attempt
            && ticket.run == old.ticket.run && ticket.attempt == 1
            && ticket.capacity == old.ticket.capacity && ticket.seq > old.ticket.seq
            && old.input == *input && old.output == *output && old.action_abi_digest == *action_abi_digest
            && vb_core::action::action_ticket_has_valid_key(*ticket)
            && plan.node(*step).is_some_and(|node| node.output.slot() == Some(*output) && matches!(node.kind, vb_core::CompiledNodeKind::Do { action, input: slot } if action == ticket.action && slot == *input))
            && crossed_repeat(prefix, plan, old.ticket)
        {
            self.completed.remove(&key);
            self.completed_envelopes.remove(&key);
            self.scheduled_tickets.remove(&key);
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

#[allow(dead_code)] // used by recovery summary replay; dead in some workspace_tests dst binaries
fn crossed_repeat(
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
            E::StepStarted { step, attempt, .. } => next_start = Some((*step, *attempt)),
            E::StepSucceeded { step, .. } => {
                if let Some(region) = plan.loop_region(*step) {
                    crossed |= next_start == Some((region.body(), previous.run_attempt))
                        && region.body() <= previous.step
                        && previous.step < region.control()
                        && matches!(
                            plan.node(*step).map(|n| &n.kind),
                            Some(vb_core::CompiledNodeKind::RepeatCheck { .. })
                        );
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
