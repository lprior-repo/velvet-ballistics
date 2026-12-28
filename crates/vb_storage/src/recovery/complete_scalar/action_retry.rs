use super::super::driver::{Driver, unsupported_kind};
use super::super::retry_rows::{self, End, Follower, Held, Next, Outcome, Row};
use super::super::{invalid, keeps_position};
use super::ScheduledAction;
use crate::{JournalEvent as E, RecordKind, recovery::RecoveryResult};
use vb_core::workflow::CompiledRetryPolicy;
use vb_core::{ActionId, ActionTicket, StepIdx};

/// An action failed, and the rows behind it have not yet said whether it is tried again.
#[derive(Debug, Clone)]
pub(in crate::recovery::complete_scalar) struct OpenFailure {
    action: ScheduledAction,
    held: Held,
    timer: Option<RetryTimer>,
    /// The rows behind the timer, or the start of a retry at once. Never more than two.
    rows: Vec<E>,
}

/// What the row of a retry timer says about the next attempt.
#[derive(Debug, Clone, Copy)]
struct RetryTimer {
    valid: bool,
    delay_ms: Option<u64>,
}

impl OpenFailure {
    pub(super) const fn new(action: ScheduledAction) -> Self {
        Self {
            action,
            held: Held::Nothing,
            timer: None,
            rows: Vec::new(),
        }
    }

    /// The run waits for the timer of the next attempt.
    pub(in crate::recovery::complete_scalar) const fn waiting(
        action: ScheduledAction,
        delay_ms: u64,
    ) -> Self {
        Self {
            action,
            held: Held::Timer,
            timer: Some(RetryTimer {
                valid: true,
                delay_ms: Some(delay_ms),
            }),
            rows: Vec::new(),
        }
    }

    /// The failed action and the delay of its retry, if nothing but the timer is open.
    pub(in crate::recovery::complete_scalar) const fn open_timer(
        &self,
    ) -> Option<(ScheduledAction, u64)> {
        match (self.held, self.timer) {
            (
                Held::Timer,
                Some(RetryTimer {
                    valid: true,
                    delay_ms: Some(delay_ms),
                }),
            ) => Some((self.action, delay_ms)),
            _ => None,
        }
    }

    fn row(&self, event: &E) -> Row {
        match event {
            E::RetryTimerScheduled { .. } => Row::Timer,
            E::StepStarted { step, .. } if *step == self.action.ticket.step => Row::Start,
            _ => Row::Other,
        }
    }
}

impl Driver<'_> {
    /// No other part of the driver sees a row before the failure in front of it is decided.
    pub(in crate::recovery::complete_scalar) fn apply_behind_failure(
        &mut self,
        failure: OpenFailure,
        event: &E,
    ) -> RecoveryResult<()> {
        match retry_rows::after(failure.held, failure.row(event)) {
            Next::Decide => self.decide_failure(&failure, event),
            Next::Wait(held) => {
                self.failure = Some(self.hold(failure, held, event)?);
                Ok(())
            }
        }
    }

    fn hold(
        &mut self,
        mut failure: OpenFailure,
        held: Held,
        event: &E,
    ) -> RecoveryResult<OpenFailure> {
        failure.held = held;
        if held == Held::Timer {
            failure.timer = Some(self.open_retry_timer(failure.action.ticket, event)?);
        } else {
            failure.rows.push(event.clone());
        }
        Ok(failure)
    }

    /// The run waits for the timer of the next attempt.
    fn open_retry_timer(&mut self, failed: ActionTicket, event: &E) -> RecoveryResult<RetryTimer> {
        let E::RetryTimerScheduled {
            run,
            seq,
            step,
            attempt,
            timer,
        } = event
        else {
            return Err(unsupported_kind(failed.step, event.record_kind()));
        };
        if *run != failed.run
            || *step != failed.step
            || *attempt != failed.run_attempt
            || timer.failed_ticket != failed
            || timer.generation != seq.get()
        {
            return Err(resolution_cut(failed.step));
        }
        self.validate_sequence(event)?;
        self.park(failed.step)?;
        Ok(RetryTimer {
            valid: timer.validate().is_ok(),
            delay_ms: timer.deadline_unix_ms.checked_sub(timer.scheduled_unix_ms),
        })
    }

    fn park(&mut self, step: StepIdx) -> RecoveryResult<()> {
        self.frame
            .mark_waiting(step)
            .and_then(|()| self.frame.set_pc(step))
            .map_err(|error| invalid(step, error.to_string()))
    }

    fn decide_failure(&mut self, failure: &OpenFailure, event: &E) -> RecoveryResult<()> {
        let failed = failure.action.ticket;
        let Some(ticket) = self.selected_retry(failure, event)? else {
            if failure.timer.is_some() {
                return Err(self.timer_without_retry(failed));
            }
            self.give_up(failed)?;
            return self.apply_settled_event(event);
        };
        if failure.timer.is_some() {
            self.settled_retry_fence = Some(failed.fencing_token);
        } else {
            self.park(failed.step)?;
        }
        self.retry_ticket = Some(ticket);
        failure
            .rows
            .iter()
            .try_for_each(|row| self.apply_row(row))?;
        self.apply_row(event)
    }

    /// The journal ends here.
    pub(in crate::recovery::complete_scalar) fn settle_failure_at_end(
        &mut self,
    ) -> RecoveryResult<()> {
        if let Some(failure) = self.failure.take() {
            let failed = failure.action.ticket;
            match retry_rows::at_end(failure.held) {
                End::NoRetry => self.give_up(failed)?,
                End::TimerOpen => self.validate_open_timer(&failure)?,
                End::TicketMissing => return Err(ticket_missing(failed.step)),
                End::ResolutionCut => return Err(resolution_cut(failed.step)),
            }
        }
        let Some(ticket) = self.owed_outcome else {
            return Ok(());
        };
        let has_handler = self.handler_of(ticket).is_some();
        settled(
            ticket.step,
            retry_rows::outcome_at_end(has_handler, self.gives_up(ticket)),
        )
    }

    fn give_up(&mut self, ticket: ActionTicket) -> RecoveryResult<()> {
        self.frame
            .mark_failed(ticket.step)
            .map_err(|error| invalid(ticket.step, error.to_string()))?;
        super::route_action_failure(self.plan, &mut self.frame, ticket.step)?;
        self.owed_outcome = (ticket.attempt > 1).then_some(ticket);
        Ok(())
    }

    /// The failure of a later attempt ends the run or starts its handler.
    pub(in crate::recovery::complete_scalar) fn settle_outcome(
        &mut self,
        event: &E,
    ) -> RecoveryResult<()> {
        let Some(ticket) = self.owed_outcome else {
            return Ok(());
        };
        let outcome = retry_rows::outcome(self.follower(ticket, event));
        if outcome != Outcome::Owed {
            self.owed_outcome = None;
        }
        settled(ticket.step, outcome)
    }

    fn follower(&self, ticket: ActionTicket, event: &E) -> Follower {
        let same = |run, attempt| run == ticket.run && attempt == ticket.run_attempt;
        match event {
            event if keeps_position(event) => Follower::Bystander,
            E::RunFailedEvent { run, attempt, .. } => Follower::RunFailed {
                same_attempt: same(*run, *attempt),
            },
            E::StepStarted {
                run, step, attempt, ..
            } => Follower::Started {
                same_attempt: same(*run, *attempt),
                handler: self.handler_of(ticket) == Some(*step),
            },
            _ => Follower::Other,
        }
    }

    fn handler_of(&self, ticket: ActionTicket) -> Option<StepIdx> {
        self.plan
            .node(ticket.step)
            .and_then(|node| node.routing.error.handler())
    }

    /// A timer row behind a failure that nothing tries again.
    fn timer_without_retry(&self, failed: ActionTicket) -> crate::recovery::RecoveryError {
        if failed.attempt > 1 {
            return outcome_missing(failed.step);
        }
        let step = self.handler_of(failed).unwrap_or(failed.step);
        unsupported_kind(step, RecordKind::RetryTimerScheduled)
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
            None => self
                .issued_action_attempts
                .get(index)
                .is_some_and(|previous| ticket.attempt == (*previous).max(1)),
        };
        if !accepted {
            return Err(invalid(
                ticket.step,
                "action retry schedule lacks selected authority",
            ));
        }
        let issued = self
            .issued_action_attempts
            .get_mut(index)
            .ok_or_else(|| invalid(ticket.step, "issued action attempt index missing"))?;
        *issued = ticket.attempt;
        Ok(())
    }

    fn validate_open_timer(&self, failure: &OpenFailure) -> RecoveryResult<()> {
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
    fn selected_retry(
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
    fn delay(&self, step: StepIdx) -> RecoveryResult<Option<u64>> {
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

fn settled(step: StepIdx, outcome: Outcome) -> RecoveryResult<()> {
    match outcome {
        Outcome::Missing => Err(outcome_missing(step)),
        Outcome::Owed | Outcome::Settled => Ok(()),
    }
}

fn outcome_missing(step: StepIdx) -> crate::recovery::RecoveryError {
    invalid(step, "action failure outcome evidence missing")
}

fn resolution_cut(step: StepIdx) -> crate::recovery::RecoveryError {
    invalid(step, "incomplete delayed retry resolution")
}

fn ticket_missing(step: StepIdx) -> crate::recovery::RecoveryError {
    invalid(step, "immediate retry lacks full selected ticket")
}

fn authority_invalid(step: StepIdx) -> crate::recovery::RecoveryError {
    invalid(step, "invalid selected immediate retry authority")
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
