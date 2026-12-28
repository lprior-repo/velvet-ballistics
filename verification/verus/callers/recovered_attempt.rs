const CALLS: [&str; 3] = ["attempt_kernel::first", "attempt_kernel::follow", "attempt_kernel::complete"];

#[path = "crates/vb_runtime/src/runtime/recovery_product/attempts.rs"]
mod attempts {
impl OwnedAttemptRows {
    pub(super) fn push(&mut self, row: &JournalEvent, workflow: &CompiledWorkflow) {
        self.attempts.push(row);
        self.selected_retry |= is_selected_retry(row, workflow);
    }

    pub(super) fn validate(
        self,
        workflow: &CompiledWorkflow,
        retained: &RecoveredRetainedInputs,
    ) -> RuntimeResult<()> {
        if !owned_replay_candidate(workflow, retained) && !self.selected_retry {
            return Ok(());
        }
        self.attempts.validate()
    }

}

impl Default for RunAttemptRows {
    fn default() -> Self {
        Self(Some(attempt_kernel::first()))
    }

}

impl RunAttemptRows {
    pub(super) fn validate(self) -> RuntimeResult<()> {
        self.0
            .is_some_and(attempt_kernel::complete)
            .then_some(())
            .ok_or_else(attempt_mismatch)
    }

}

impl RowReader for RunAttemptRows {
    fn push(&mut self, row: &JournalEvent) {
        self.0 = self
            .0
            .and_then(|at| attempt_kernel::follow(at, attempt_row(row)));
    }

}

fn attempt_row(event: &JournalEvent) -> AttemptRow {
    match event {
        // The attempt of an action, not of its run.
        JournalEvent::ActionFailedEvent { .. } => AttemptRow::Carries(None),
        JournalEvent::RunFailedEvent { attempt, .. } => AttemptRow::Failed(*attempt),
        JournalEvent::RetryCheckpoint { attempt, .. } => AttemptRow::Granted(*attempt),
        JournalEvent::RunContinuation { carrier } => {
            AttemptRow::Runs(carrier.header().actual_attempt())
        }
        JournalEvent::StepStarted { attempt, .. } => AttemptRow::Runs(*attempt),
        _ => AttemptRow::Carries(event.attempt()),
    }
}

}

