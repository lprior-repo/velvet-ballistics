impl Shard {
    /// Commits a failure and the start of its handler as one batch, so that no journal ends
    /// between them. On a refusal the run still waits for its action.
    fn commit_handled_failure(
        &mut self,
        run: RunId,
        preflight: &ActionFailurePreflight,
        code: vb_core::ActionFailureCode,
    ) -> RuntimeResult<()> {
        self.gate_compat_run_start(run)?;
        let mut state = self
            .run_state_get(run)
            .ok_or(RuntimeError::RunNotFound)?
            .clone();
        apply_action_failure_preflight(&mut state, preflight)?;
        let before = self.take_run_state(run)?;
        let pending = self.pending_action_remove(run);
        match self.drive_handler(run, state, preflight, code) {
            Ok(()) => Ok(()),
            Err(DriveApplyFailure::AfterCommit(error)) => Err(error),
            Err(DriveApplyFailure::BeforeCommit(error)) => {
                self.await_failed_action(run, before, pending)?;
                Err(error)
            }
            Err(DriveApplyFailure::FailureWithoutRoom) => {
                self.await_failed_action(run, before, pending)?;
                self.commit_immediate_retry_budget_failure(run, preflight, code)
            }
        }
    }

    fn drive_handler(
        &mut self,
        run: RunId,
        mut state: RunState,
        preflight: &ActionFailurePreflight,
        code: vb_core::ActionFailureCode,
    ) -> Result<(), DriveApplyFailure> {
        let mut evidence =
            EvidenceCollector::behind_failure(crate::engine::types::FailedAction {
                step: preflight.ticket.step,
                action: preflight.ticket.action,
                attempt: preflight.ticket.attempt,
                code,
            });
        let result = self.drive_state(run, &mut state, self.step_budget_per_tick, &mut evidence);
        // A batch without room for one step would leave the failure alone in the journal.
        if evidence.is_failure_alone()
            && matches!(
                result,
                Ok(RuntimeSignal::Continue | RuntimeSignal::StepBudgetExhausted)
            )
        {
            return Err(DriveApplyFailure::BeforeCommit(RuntimeError::from(
                vb_storage::JournalError::QueueFull,
            )));
        }
        self.apply_drive_result(run, state, result, &mut evidence)
    }

    /// Puts the run back to where it waits for the result of its action.
    fn await_failed_action(
        &mut self,
        run: RunId,
        before: RunState,
        pending: Option<ActionTicket>,
    ) -> RuntimeResult<()> {
        self.run_state_insert(run, before)?;
        if let Some(ticket) = pending {
            self.pending_action_insert(run, ticket)?;
        }
        Ok(())
    }
}
