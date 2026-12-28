const CALLS: [&str; 4] = ["retry_rows::after", "retry_rows::at_end", "retry_rows::outcome", "retry_rows::outcome_at_end"];

#[path = "crates/vb_storage/src/recovery/complete_scalar/action_retry.rs"]
mod action_retry {
impl OpenFailure {
    pub(super) const fn new(action: ScheduledAction) -> Self {
        Self {
            action,
            held: Held::Nothing,
            timer: None,
            rows: Vec::new(),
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

}

fn settled(step: StepIdx, outcome: Outcome) -> RecoveryResult<()> {
    match outcome {
        Outcome::Missing => Err(outcome_missing(step)),
        Outcome::Owed | Outcome::Settled => Ok(()),
    }
}

}

