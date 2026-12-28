const CALLS: [&str; 2] = ["decision_kernel::after", "decision_kernel::is_taken"];

#[path = "crates/vb_runtime/src/runtime/recovery_product/immediate_retry.rs"]
mod immediate_retry {
impl ImmediateRetryRows {
    pub(super) fn push(&mut self, row: &JournalEvent, workflow: &CompiledWorkflow) {
        match row {
            JournalEvent::ActionFailedEvent {
                run,
                step,
                action,
                attempt,
                ..
            } => {
                let ticket = self.tickets.get(&(*step, *action, *attempt));
                self.failed = Some(FailedAction {
                    run: *run,
                    step: *step,
                    action: *action,
                    ticket: ticket.filter(|ticket| ticket.run == *run).copied(),
                    decision: Decision::Open,
                });
                return;
            }
            JournalEvent::ActionScheduledTicket { run, ticket, .. } if ticket.run == *run => {
                let key = (ticket.step, ticket.action, ticket.attempt);
                self.tickets.insert(key, *ticket);
            }
            _ => {}
        }
        if let Some(failed) = &mut self.failed {
            failed.decision = decision_kernel::after(failed.decision, failed.row(row, workflow));
        }
    }

    pub(super) fn validate(&self, workflow: &CompiledWorkflow) -> RuntimeResult<()> {
        let Some(failed) = &self.failed else {
            return Ok(());
        };
        if remaining_immediate_retry(failed, workflow)?.is_none()
            || decision_kernel::is_taken(failed.decision)
        {
            return Ok(());
        }
        Err(RuntimeError::RecoveryCannotResume {
            reason: String::from("immediate_retry_decision_missing"),
        })
    }

}

}

#[path = "crates/vb_runtime/src/runtime/recovery_product/immediate_retry/failed_action.rs"]
mod failed_action {
impl FailedAction {
    pub(super) fn row(&self, row: &JournalEvent, workflow: &CompiledWorkflow) -> Row {
        if vb_storage::recovery::complete_scalar::keeps_position(row) {
            return Row::Bystander;
        }
        let Some(ticket) = self.ticket else {
            return Row::Other;
        };
        let same = |run, attempt| run == self.run && attempt == ticket.run_attempt;
        match row {
            JournalEvent::RunFailedEvent { run, attempt, .. } if same(*run, *attempt) => {
                Row::RunFailed
            }
            JournalEvent::StepStarted {
                run, step, attempt, ..
            } if same(*run, *attempt) => self.started(*step, workflow),
            JournalEvent::ActionScheduledTicket {
                run, ticket: next, ..
            } if *run == self.run
                && succession::follows(attempt_of(&ticket), attempt_of(next)) =>
            {
                Row::NextAttempt
            }
            _ => Row::Other,
        }
    }

    fn started(&self, step: StepIdx, workflow: &CompiledWorkflow) -> Row {
        let handler = crate::recovery::handler_route_for_failure(workflow, self.step);
        if handler.is_some_and(|route| route.handler == step) {
            Row::HandlerStarted
        } else if step == self.step {
            Row::StepRestarted
        } else {
            Row::Other
        }
    }

}

}

