const CALLS: [&str; 1] = ["recovery_replay_step_limit::within"];

#[path = "crates/vb_storage/src/recovery/complete_scalar/driver/events.rs"]
mod events {
impl Driver<'_> {
    pub(in crate::recovery::complete_scalar) fn apply_row(
        &mut self,
        event: &E,
    ) -> RecoveryResult<()> {
        self.validate_sequence(event)?;
        self.close_admission_prefix(event);
        self.dispatch_event(event)?;
        self.validate_step_budget()
    }

    fn dispatch_event(&mut self, event: &E) -> RecoveryResult<()> {
        match event {
            E::RunResumed { .. }
                if self.accepted
                    && self.admitted
                    && self.started
                    && !self.finished
                    && !self.terminal =>
            {
                Ok(())
            }
            E::RunAccepted { .. }
            | E::RunAdmission { .. }
            | E::RunAdmissionBudget { .. }
            | E::RunContinuation { .. }
            | E::CompatibilityDecisionEvent { .. }
            | E::TenantAdmissionEvent { .. }
            | E::RunBudgetOriginEvent { .. }
            | E::PolicyDecisionEvent { .. }
            | E::GateOpenedEvent { .. }
            | E::GateDecisionEvent { .. }
            | E::GateOpenedBoundEvent { .. }
            | E::GateDecisionBoundEvent { .. } => self.apply_admission_event(event),
            E::RetryCheckpoint { attempt, step, .. } if self.accepted => {
                self.rewind(*attempt, *step)
            }
            E::StepStarted { .. }
            | E::SlotWrittenEvent { .. }
            | E::StepSucceeded { .. }
            | E::StepFailed { .. }
            | E::AskScheduledEvent { .. }
            | E::AskAnsweredEvent { .. }
            | E::AskTimedOutEvent { .. }
            | E::SuspensionDeadlineEvent { .. }
            | E::ActionFailedEvent { .. }
            | E::RunFailedEvent { .. } => self.apply_execution_event(event),
            E::ActionScheduledTicket { .. } | E::ActionCompletedEnvelope { .. } => {
                self.apply_action_event(event)
            }
            E::WaitResolvedEvent { step, attempt, .. }
                if self.settled_retry_fence.is_some()
                    && self.retry_ticket.is_some_and(|ticket| {
                        ticket.step == *step && ticket.run_attempt == *attempt
                    }) =>
            {
                Ok(())
            }
            E::WaitScheduledEvent { .. } | E::WaitResolvedEvent { .. } => {
                self.apply_wait_event(event)
            }
            E::RunFinished { .. } => self.apply_finished_event(event),
            _ => Err(self.unsupported_event(event)),
        }
    }

    fn apply_wait_event(&mut self, event: &E) -> RecoveryResult<()> {
        match event {
            E::WaitScheduledEvent { step, attempt, .. } => {
                if let Some(K::WaitUntil { deadline_slot }) =
                    self.plan.node(*step).map(|node| &node.kind)
                {
                    // A dynamic answer or action result can supply the deadline.
                    let deadline = self
                        .frame
                        .read_slot(*deadline_slot)
                        .map_err(|e| invalid(*step, e.to_string()))?;
                    vb_core::engine::suspension::validate_numeric(*deadline, "deadline")
                        .map_err(|e| invalid(*step, e.to_string()))?;
                }
                self.wait_scheduled(*step, *attempt)
            }
            E::WaitResolvedEvent { step, attempt, .. } => self.wait_resolved(*step, *attempt),
            _ => Err(self.unsupported_event(event)),
        }
    }

    fn validate_step_budget(&self) -> RecoveryResult<()> {
        if !recovery_replay_step_limit::within(self.frame.executed(), self.max_total_steps) {
            return Err(invalid(
                self.frame.pc(),
                "bound trace exceeds workflow step budget",
            ));
        }
        Ok(())
    }

}
}
