use super::{FailedAction, attempt_of, succession};
use super::decision_kernel::Row;
use vb_core::{CompiledWorkflow, StepIdx};
use vb_storage::JournalEvent;

impl FailedAction {
    /// A row behind the failure, as far as it is about the ticket that failed.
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
