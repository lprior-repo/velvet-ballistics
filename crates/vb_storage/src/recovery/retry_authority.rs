use super::{
    ActionReplayTracker, ActionScheduleEvidence, RecoveryError, RecoveryResult,
    action_record_kernel,
};
use crate::retry_timer::RetryTimerV1;
#[path = "invocation_kernel.rs"]
mod invocation_kernel;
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
        if invocation_kernel::may_issue_again(
            self.is_settled(key, old.ticket),
            continues_schedule(old, prefix.last(), event),
            dispatches(plan, *ticket, old),
            crossed_loop(prefix, plan, old.ticket)
                || ticket.run_attempt > old.ticket.run_attempt && ticket.attempt == 1,
        ) {
            self.completed.remove(&key);
            self.failed.remove(&key);
            self.completed_envelopes.remove(&key);
            self.scheduled_tickets.remove(&key);
        }
    }

    /// Whether a ticket that no retry was selected for may stand at the attempt `offered`,
    /// behind the last ticket of its step, which stood at `last`.
    pub(crate) const fn attempt_follows(last: u16, offered: u16, new_call: bool) -> bool {
        invocation_kernel::attempt_follows(last, offered, new_call)
    }

    /// The last invocation of this step is over: it completed, or it failed with
    /// no retry outstanding.
    fn is_settled(&self, key: (ActionId, StepIdx), old: ActionTicket) -> bool {
        invocation_kernel::settled(
            self.failed.contains(&key),
            self.completed.contains(&key),
            self.retry_attempts.contains_key(&key),
            self.completed_envelopes
                .get(&key)
                .is_some_and(|end| end.ticket == old),
        )
    }

    pub(crate) fn authorize_retry(&mut self, timer: &RetryTimerV1) -> RecoveryResult<()> {
        timer.validate().map_err(|_| invalid(timer.failed_ticket))?;
        let ticket = timer.failed_ticket;
        let key = (ticket.action, ticket.step);
        if !action_record_kernel::may_grant_retry(
            self.failed.contains(&key),
            self.completed.contains(&key),
            action_record_kernel::compare(
                self.scheduled_tickets
                    .get(&key)
                    .map(|old| old.ticket == ticket),
            ),
            self.retry_attempts.contains_key(&key),
        ) {
            return Err(invalid(ticket));
        }
        self.retry_attempts.insert(key, timer.next_attempt);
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
/// number, starting from the first attempt or, in older journals, the one reached.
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
    let same_payload = *scheduled_run == *run
        && old.input == *input
        && old.output == *output
        && old.action_abi_digest == *action_abi_digest;
    let operator_redrive = *attempt > old.ticket.run_attempt
        && ticket.run_attempt == *attempt
        && ticket.attempt == 1
        && ticket.step == old.ticket.step
        && ticket.action == old.ticket.action
        && ticket.capacity == old.ticket.capacity
        && ticket.seq > old.ticket.seq;
    invocation_kernel::continues(
        invocation_kernel::Start {
            run: run.get(),
            step: step.get(),
            run_attempt: *attempt,
            row: start.get(),
        },
        seq.get(),
        schedule(*ticket),
        schedule(old.ticket),
        same_payload,
    ) || (operator_redrive
        && start.get().checked_add(1) == Some(seq.get())
        && *scheduled_run == *run
        && *step == old.ticket.step)
}

fn schedule(ticket: ActionTicket) -> invocation_kernel::Schedule {
    invocation_kernel::Schedule {
        run: ticket.run.get(),
        step: ticket.step.get(),
        run_attempt: ticket.run_attempt,
        attempt: ticket.attempt,
        capacity: ticket.capacity,
        sequence: ticket.seq.get(),
    }
}

fn dispatches(
    plan: &vb_core::CompiledWorkflow,
    ticket: ActionTicket,
    old: &ActionScheduleEvidence,
) -> bool {
    let Some(node) = plan.node(ticket.step) else {
        return false;
    };
    let vb_core::CompiledNodeKind::Do { action, input } = node.kind else {
        return false;
    };
    invocation_kernel::dispatches(
        vb_core::action::action_ticket_has_valid_key(ticket),
        action == ticket.action,
        input == old.input,
        node.output.slot() == Some(old.output),
    )
}

/// Whether a loop around the step went back to its body since the step's last
/// invocation ended.
fn crossed_loop(
    history: &[crate::JournalEvent],
    plan: &vb_core::CompiledWorkflow,
    previous: ActionTicket,
) -> bool {
    let mut search = invocation_kernel::Search {
        crossed: false,
        next_start: None,
    };
    for event in history.iter().rev() {
        match invocation_kernel::look_back(
            search,
            row(event, plan, previous),
            previous.step.get(),
            previous.run_attempt,
        ) {
            invocation_kernel::Look::Further(next) => search = next,
            invocation_kernel::Look::Decided(crossed) => return crossed,
        }
    }
    false
}

fn row(
    event: &crate::JournalEvent,
    plan: &vb_core::CompiledWorkflow,
    previous: ActionTicket,
) -> invocation_kernel::Row {
    use crate::JournalEvent as E;
    use invocation_kernel::Row;
    match event {
        E::ActionCompletedEnvelope { ticket, .. } if ticket.step == previous.step => Row::Ended {
            same_ticket: *ticket == previous,
        },
        E::ActionFailedEvent { step, attempt, .. } if *step == previous.step => Row::Ended {
            same_ticket: *attempt == previous.attempt,
        },
        E::StepStarted { step, attempt, .. } => Row::Started {
            step: step.get(),
            run_attempt: *attempt,
        },
        E::StepSucceeded { step, .. } => {
            plan.loop_region(*step)
                .map_or(Row::Other, |region| Row::LoopControl {
                    body: region.body().get(),
                    control: region.control().get(),
                })
        }
        _ => Row::Other,
    }
}

fn invalid(ticket: ActionTicket) -> RecoveryError {
    RecoveryError::ReplayDivergence {
        step: ticket.step,
        detail: "invalid durable retry authority".into(),
    }
}
