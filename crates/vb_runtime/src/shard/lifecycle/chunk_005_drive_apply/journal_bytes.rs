impl Shard {
    pub(crate) fn journal_batch_bytes(&self, events: &[RuntimeJournalEvent]) -> RuntimeResult<u64> {
        let Some(first) = events.first() else {
            return Ok(0);
        };
        let run = first.run_id();
        let seq = self.journal_sequence_for(run);
        crate::journal::charged_attempt_bytes(
            self.journal.as_ref(),
            events,
            seq,
            self.journal_attempt_for(run),
        )
    }

    pub(crate) fn journal_event_bytes(&self, event: &RuntimeJournalEvent) -> RuntimeResult<u64> {
        self.journal_batch_bytes(core::slice::from_ref(event))
    }

    fn charge_drive_journal_bytes(
        &self,
        state: &mut RunState,
        events: &[RuntimeJournalEvent],
    ) -> RuntimeResult<bool> {
        let next = self.journal_bytes_after_append(state, events)?;
        if Self::journal_bytes_exceeds_budget(state, next) {
            return Ok(false);
        }
        state.journal_bytes_written = next;
        Ok(true)
    }

    pub(crate) fn journal_bytes_after_append(
        &self,
        state: &RunState,
        events: &[RuntimeJournalEvent],
    ) -> RuntimeResult<u64> {
        let bytes = self.journal_batch_bytes(events)?;
        crate::shard::journal_ledger::advance(state.journal_bytes_written, bytes)
            .ok_or(RuntimeError::EncodeFailed)
    }

    pub(crate) fn journal_bytes_exceeds_budget(state: &RunState, projected: u64) -> bool {
        let budget = state.admission.as_ref().and_then(|a| a.budget());
        crate::shard::journal_ledger::over_budget(
            projected,
            budget.map(|budget| budget.max_journal_bytes_total),
        )
    }

    fn command_journal_bytes_exceeds(
        &self,
        state: &RunState,
        events: &[RuntimeJournalEvent],
    ) -> RuntimeResult<bool> {
        let next = self.journal_bytes_after_append(state, events)?;
        Ok(Self::journal_bytes_exceeds_budget(state, next))
    }

    fn record_command_journal_events<const N: usize>(
        &mut self,
        run: RunId,
        events: [RuntimeJournalEvent; N],
    ) -> RuntimeResult<()> {
        let state = self.run_state_get(run).ok_or(RuntimeError::RunNotFound)?;
        let next = self.journal_bytes_after_append(state, &events)?;
        self.commit_command_events(run, events, next)
    }

    fn commit_command_events<const N: usize>(
        &mut self,
        run: RunId,
        events: [RuntimeJournalEvent; N],
        next: u64,
    ) -> RuntimeResult<()> {
        self.append_journal_events_atomically(events)?;
        self.run_state_get_mut(run)
            .ok_or(RuntimeError::RunNotFound)?
            .journal_bytes_written = next;
        Ok(())
    }

    fn append_command_journal_events<const N: usize>(
        &mut self,
        run: RunId,
        events: [RuntimeJournalEvent; N],
    ) -> RuntimeResult<bool> {
        let state = self.run_state_get(run).ok_or(RuntimeError::RunNotFound)?;
        let next = self.journal_bytes_after_append(state, &events)?;
        if Self::journal_bytes_exceeds_budget(state, next) {
            return Ok(true);
        }
        self.commit_command_events(run, events, next)?;
        Ok(false)
    }

    /// Fails a run in the run map whose command does not fit the journal budget.
    fn fail_command_run_on_journal_budget(&mut self, run: RunId) -> RuntimeResult<()> {
        self.reserve_terminal_run_slot(run)?;
        self.reserve_checked_out_run_slot(run)?;
        let state = self
            .run_state_get(run)
            .cloned()
            .ok_or(RuntimeError::RunNotFound)?;
        let failed = self.commit_budget_failure(run, state.frame.pc(), &state)?;
        self.retire_failed_run(run, failed)?;
        self.apply(run, RuntimeEvent::Fail)
    }

    /// Fails a checked-out run. On `BeforeCommit` the caller restores its copy, and also when
    /// the batch holds the failure of an action: that run ends where the action failed.
    fn fail_run_on_journal_budget(
        &mut self,
        run: RunId,
        state: RunState,
        trace_events: Vec<TraceEvent>,
    ) -> Result<(), DriveApplyFailure> {
        if matches!(trace_events.first(), Some(TraceEvent::ActionFailed { .. })) {
            return Err(DriveApplyFailure::FailureWithoutRoom);
        }
        self.reserve_terminal_run_slot(run)
            .map_err(DriveApplyFailure::BeforeCommit)?;
        let failed = self
            .commit_budget_failure(run, state.frame.pc(), &state)
            .map_err(DriveApplyFailure::BeforeCommit)?;
        self.publish_failed_run(run, failed, trace_events)
    }

    fn publish_failed_run(
        &mut self,
        run: RunId,
        failed: RunState,
        trace_events: Vec<TraceEvent>,
    ) -> Result<(), DriveApplyFailure> {
        self.push_trace_events(trace_events);
        self.fail_run_state_after_journaled(run, failed)
            .map_err(DriveApplyFailure::AfterCommit)?;
        self.apply(run, RuntimeEvent::Fail)
            .map_err(DriveApplyFailure::AfterCommit)
    }
}
