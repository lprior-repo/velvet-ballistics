use super::super::{driver::Driver, invalid};
use crate::{
    JournalEvent as E,
    recovery::{ActionReplayTracker, RecoveryResult},
};
use vb_core::{ActionId, ActionTicket, StepIdx};

impl Driver<'_> {
    pub(super) fn require_failure_outcome(&self, tail: &[E]) -> RecoveryResult<()> {
        let ticket = self
            .action
            .as_ref()
            .ok_or_else(|| invalid(self.frame.pc(), "failed action missing"))?
            .ticket;
        if ticket.attempt <= 1 {
            return Ok(());
        }
        let handler = self
            .plan
            .node(ticket.step)
            .and_then(|node| node.routing.error.handler());
        let next = tail
            .iter()
            .find(|event| !super::super::keeps_position(event));
        let resolved = match next {
            // The server died before the handler wrote its first row.
            None => handler.is_some() && self.gives_up(ticket),
            Some(E::RunFailedEvent { run, attempt, .. }) => {
                *run == ticket.run && *attempt == ticket.run_attempt
            }
            Some(E::StepStarted {
                run, step, attempt, ..
            }) => *run == ticket.run && *attempt == ticket.run_attempt && handler == Some(*step),
            _ => false,
        };
        if resolved {
            Ok(())
        } else {
            Err(invalid(
                ticket.step,
                "action failure outcome evidence missing",
            ))
        }
    }

    /// A retry without a delay is decided in the batch of its failure. A journal that
    /// ends behind the failure of an older release may still owe that decision.
    fn gives_up(&self, ticket: ActionTicket) -> bool {
        self.plan.node(ticket.step).is_some_and(|node| {
            node.retry.is_none_or(|policy| {
                policy.delay_ms > 0
                    || !vb_core::action::retry::can_advance(ticket.attempt, policy.max_attempts)
            })
        })
    }

    pub(super) fn validate_failed_schedule(
        &self,
        step: StepIdx,
        action: ActionId,
        attempt: u16,
    ) -> RecoveryResult<()> {
        if self.action.as_ref().is_none_or(|issued| {
            issued.ticket.step != step
                || issued.ticket.action != action
                || issued.ticket.attempt != attempt
        }) {
            return Err(invalid(step, "action failure differs from issued ticket"));
        }
        Ok(())
    }

    pub(super) fn validate_retry_schedule(&mut self, ticket: ActionTicket) -> RecoveryResult<()> {
        let index = ticket.step.as_usize();
        let accepted = match self.retry_ticket.take() {
            Some(expected) => expected == ticket,
            None => self.is_next_call(ticket),
        };
        if !accepted {
            return Err(invalid(
                ticket.step,
                "action retry schedule lacks selected authority",
            ));
        }
        let (Some(attempt), Some(call)) = (
            self.issued_action_attempts.get_mut(index),
            self.issued_action_calls.get_mut(index),
        ) else {
            return Err(invalid(ticket.step, "issued action attempt index missing"));
        };
        *attempt = ticket.attempt;
        *call = ticket.seq.get();
        Ok(())
    }

    /// A ticket for a later place in the run than the last one of its step begins a call.
    fn is_next_call(&self, ticket: ActionTicket) -> bool {
        let index = ticket.step.as_usize();
        let (Some(attempt), Some(call)) = (
            self.issued_action_attempts.get(index),
            self.issued_action_calls.get(index),
        ) else {
            return false;
        };
        let sequence = ticket.seq.get();
        let new_call = sequence > *call && sequence == self.frame.executed();
        ActionReplayTracker::attempt_follows(*attempt, ticket.attempt, new_call)
    }

    pub(super) fn selected_retry(&self, tail: &[E]) -> RecoveryResult<Option<ActionTicket>> {
        let old = self
            .action
            .as_ref()
            .ok_or_else(|| invalid(self.frame.pc(), "failed action missing"))?;
        let (start, schedule, delay) = match tail {
            [
                E::RetryTimerScheduled {
                    run,
                    seq,
                    step,
                    attempt,
                    timer,
                },
                start,
                E::WaitResolvedEvent {
                    run: resolved_run,
                    step: resolved_step,
                    attempt: resolved_attempt,
                    ..
                },
                schedule,
                ..,
            ] if *run == old.ticket.run
                && *step == old.ticket.step
                && *attempt == old.ticket.run_attempt
                && timer.failed_ticket == old.ticket
                && timer.generation == seq.get()
                && *resolved_run == *run
                && *resolved_step == *step
                && *resolved_attempt == *attempt =>
            {
                timer
                    .validate()
                    .map_err(|_| invalid(*step, "invalid delayed retry timer"))?;
                (
                    Some(start),
                    Some(schedule),
                    timer.deadline_unix_ms.checked_sub(timer.scheduled_unix_ms),
                )
            }
            [E::RetryTimerScheduled { .. }, ..] => {
                return Err(invalid(
                    old.ticket.step,
                    "incomplete delayed retry resolution",
                ));
            }
            _ => (tail.first(), tail.get(1), Some(0)),
        };
        let Some(E::StepStarted {
            run, step, attempt, ..
        }) = start
        else {
            return Ok(None);
        };
        if *step != old.ticket.step {
            return Ok(None);
        }
        let Some(E::ActionScheduledTicket {
            run: scheduled_run,
            ticket,
            input,
            output,
            action_abi_digest,
            ..
        }) = schedule
        else {
            return Err(invalid(*step, "immediate retry lacks full selected ticket"));
        };
        let policy = self
            .plan
            .node(*step)
            .and_then(|node| node.retry)
            .ok_or_else(|| invalid(*step, "immediate retry policy missing"))?;
        if Some(policy.delay_ms) != delay
            || *run != old.ticket.run
            || *scheduled_run != *run
            || *attempt != old.ticket.run_attempt
            || policy.max_attempts != old.ticket.capacity
            || old.ticket.attempt.checked_add(1) != Some(ticket.attempt)
            || ticket.attempt > policy.max_attempts
            || (policy.delay_ms > 0 && old.ticket.seq.get() != self.frame.executed())
            || !same_retry_identity(old.ticket, *ticket)
            || old.input != *input
            || old.output != *output
            || old.abi_digest != *action_abi_digest
        {
            return Err(invalid(*step, "invalid selected immediate retry authority"));
        }
        Ok(Some(*ticket))
    }
}

fn same_retry_identity(old: ActionTicket, next: ActionTicket) -> bool {
    next.run == old.run
        && next.step == old.step
        && next.action == old.action
        && next.run_attempt == old.run_attempt
        && next.capacity == old.capacity
        && next.seq == old.seq
        && next.idempotency_key == old.idempotency_key
        && next.fencing_token > old.fencing_token
        && vb_core::action::action_ticket_has_valid_key(next)
}
