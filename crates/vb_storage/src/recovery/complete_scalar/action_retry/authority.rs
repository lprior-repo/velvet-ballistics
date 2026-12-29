//! Which schedule may follow a failed action.
use super::super::super::driver::Driver;
use super::super::super::invalid;
use super::{OpenFailure, authority_invalid, resolution_cut, ticket_missing};
use crate::{
    JournalEvent as E,
    recovery::{ActionReplayTracker, RecoveryResult},
};
use vb_core::workflow::CompiledRetryPolicy;
use vb_core::{ActionId, ActionTicket, StepIdx};

impl Driver<'_> {
    pub(in crate::recovery::complete_scalar) fn validate_failed_schedule(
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

    pub(in crate::recovery::complete_scalar) fn validate_retry_schedule(
        &mut self,
        ticket: ActionTicket,
    ) -> RecoveryResult<()> {
        let index = ticket.step.as_usize();
        let accepted = match self.retry_ticket.take() {
            Some(expected) => expected == ticket,
            None => self.is_next_call(ticket) || self.is_operator_redrive(ticket),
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

    /// An operator redrive starts a fresh run attempt from the failed step. Its
    /// action attempt counter is reset by checkpoint restoration, so attempt one
    /// is valid even when the prior run attempt exhausted its retry budget.
    fn is_operator_redrive(&self, ticket: ActionTicket) -> bool {
        let index = ticket.step.as_usize();
        let (Some(attempt), Some(call)) = (
            self.issued_action_attempts.get(index),
            self.issued_action_calls.get(index),
        ) else {
            return false;
        };
        ticket.run_attempt == self.run_attempt()
            && ticket.attempt == 1
            && ticket.seq.get() == *call
            && *attempt >= ticket.capacity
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

    pub(super) fn validate_open_timer(&self, failure: &OpenFailure) -> RecoveryResult<()> {
        let failed = failure.action.ticket;
        let delay = failure.delay(failed.step)?;
        let policy = self.retry_policy(failed.step)?;
        if !self.policy_allows(policy, failed, delay) {
            return Err(authority_invalid(failed.step));
        }
        Ok(())
    }

    fn retry_policy(&self, step: StepIdx) -> RecoveryResult<CompiledRetryPolicy> {
        self.plan
            .node(step)
            .and_then(|node| node.retry)
            .ok_or_else(|| invalid(step, "immediate retry policy missing"))
    }

    fn policy_allows(
        &self,
        policy: CompiledRetryPolicy,
        failed: ActionTicket,
        delay: Option<u64>,
    ) -> bool {
        Some(policy.delay_ms) == delay
            && policy.max_attempts == failed.capacity
            && (policy.delay_ms == 0 || failed.seq.get() == self.frame.executed())
    }

    /// The ticket of the next attempt, if `schedule` and the rows held before it are a retry.
    pub(super) fn selected_retry(
        &self,
        failure: &OpenFailure,
        schedule: &E,
    ) -> RecoveryResult<Option<ActionTicket>> {
        let old = failure.action;
        if failure.timer.is_some() && !waited_out(old.ticket, failure.rows.get(1)) {
            return Err(resolution_cut(old.ticket.step));
        }
        let delay = failure.delay(old.ticket.step)?;
        let Some(E::StepStarted {
            run, step, attempt, ..
        }) = failure.rows.first()
        else {
            return Ok(None);
        };
        if *step != old.ticket.step {
            return Ok(None);
        }
        let E::ActionScheduledTicket {
            run: scheduled_run,
            ticket,
            input,
            output,
            action_abi_digest,
            ..
        } = schedule
        else {
            return Err(ticket_missing(*step));
        };
        let policy = self.retry_policy(*step)?;
        if !self.policy_allows(policy, old.ticket, delay)
            || *run != old.ticket.run
            || *scheduled_run != *run
            || *attempt != old.ticket.run_attempt
            || old.ticket.attempt.checked_add(1) != Some(ticket.attempt)
            || ticket.attempt > policy.max_attempts
            || !same_retry_identity(old.ticket, *ticket)
            || old.input != *input
            || old.output != *output
            || old.abi_digest != *action_abi_digest
        {
            return Err(authority_invalid(*step));
        }
        Ok(Some(*ticket))
    }
}

impl OpenFailure {
    pub(super) fn delay(&self, step: StepIdx) -> RecoveryResult<Option<u64>> {
        match self.timer {
            None => Ok(Some(0)),
            Some(timer) if timer.valid => Ok(timer.delay_ms),
            Some(_) => Err(invalid(step, "invalid delayed retry timer")),
        }
    }
}

/// Whether this row ends the wait for the next attempt of the ticket.
fn waited_out(failed: ActionTicket, row: Option<&E>) -> bool {
    matches!(row, Some(E::WaitResolvedEvent { run, step, attempt, .. })
        if *run == failed.run && *step == failed.step && *attempt == failed.run_attempt)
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
