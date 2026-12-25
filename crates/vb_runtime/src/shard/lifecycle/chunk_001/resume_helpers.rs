impl Shard {
    fn restore_recovered_timer_boundary(
        &mut self,
        run: RunId,
        boundary: crate::recovery::RecoveredTimerSuspension,
        kind: PendingTimerKind,
    ) -> RuntimeResult<()> {
        self.restore_recovered_timer(run, boundary.step(), boundary.boundary_seq(), kind)
    }

    fn restore_recovered_timer(
        &mut self,
        run: RunId,
        step: StepIdx,
        boundary_seq: vb_storage::EventSeq,
        kind: PendingTimerKind,
    ) -> RuntimeResult<()> {
        let deadline = match self.run_state_get(run) {
            Some(state) => awaiting_deadline(state, step),
            None => return Err(RuntimeError::RunNotFound),
        };
        let generation = crate::shard::timer_authority::journal_generation(boundary_seq.get(), 0)
            .ok_or(RuntimeError::InvalidTimerFire)?;
        self.install_scheduled_timer(
            run,
            PendingTimer {
                step,
                kind,
                generation,
                deadline,
            },
        )?;
        Ok(())
    }

    fn validate_run_exists(&self, run: RunId) -> Result<(), ResumeError> {
        if !self.run_state_contains(run) {
            return Err(ResumeError::RunIdNotFound { run_id: run });
        }
        Ok(())
    }

    fn get_runtime_state_or_running(&self, run: RunId) -> RuntimeState {
        self.runtime_state_get(run).unwrap_or(RuntimeState::Running)
    }

    /// A live wait, timer, ask authority or authoritative pending action already
    /// owns the suspension. Resuming it must keep that authority and journal
    /// nothing. A stale or over-budget action is not live, so the drive still
    /// refuses it as before.
    fn has_live_suspension(&self, run: RunId) -> bool {
        self.pending_timer_get(run).is_some()
            || self.current_pending_ask_ticket(run).is_some()
            || self.has_authoritative_pending_action(run)
    }

    /// Mirrors the drive's fast path for a live action: same ticket, fence and
    /// budgets. The budget checks run on a clone, so nothing here mutates the run.
    fn has_authoritative_pending_action(&self, run: RunId) -> bool {
        let (Some(ticket), Some(state)) = (self.pending_action_get(run), self.run_state_get(run))
        else {
            return false;
        };
        if state.frame.pc() != ticket.step || ticket.run != state.frame.run_id() {
            return false;
        }
        if crate::shard::helpers::validate_action_completion(state, ticket).is_err()
            || self.require_current_fencing_token(ticket).is_err()
        {
            return false;
        }
        let mut probe = state.clone();
        let signal = RuntimeSignal::AwaitingAction(ticket);
        Self::transition_tick_budget(&probe, self.step_budget_per_tick).is_ok()
            && Self::check_drive_signal_budgets(&mut probe, self.open_gate_count(run), &signal)
                .is_ok()
    }

    /// Read-only compat check that a resume of a live suspension must pass,
    /// since the drive that would have applied it is skipped.
    fn gate_compat_for_resume(&self, run: RunId) -> RuntimeResult<()> {
        let Some(journal) = self.journal.storage_journal() else {
            return Ok(());
        };
        vb_storage::compat::gate_run_start(&journal, run)
            .map(|_| ())
            .map_err(|error| RuntimeError::compat_gate_blocked(run, error))
    }

    fn append_resumed_event(&mut self, run: RunId) -> Result<u64, ResumeError> {
        if !self.is_run_tracked(run) {
            return Err(ResumeError::IncompleteHydration { run_id: run });
        }
        self.apply(run, RuntimeEvent::Resume)
            .map_err(ResumeError::journal_append_failed_with_source)?;
        let timestamp = current_timestamp();
        let resumed_event = RuntimeJournalEvent::Resumed { run, timestamp };
        if let Err(source) = self.record_command_journal_events(run, [resumed_event]) {
            self.apply(run, RuntimeEvent::ResumeRollback)
                .map_err(ResumeError::journal_append_failed_with_source)?;
            return Err(ResumeError::journal_append_failed_with_source(source));
        }
        Ok(timestamp)
    }

    fn is_run_tracked(&self, run: RunId) -> bool {
        self.runtime_state_get(run).is_some()
    }

    fn observe_resume_drive_result(
        &mut self,
        run: RunId,
        result: RuntimeResult<()>,
    ) -> Result<(), ResumeError> {
        if let Err(source) = result {
            return Err(self.restore_resumable_after_drive_failure(run, source));
        }
        Ok(())
    }

    fn restore_resumable_after_drive_failure(
        &mut self,
        run: RunId,
        source: RuntimeError,
    ) -> ResumeError {
        match self.apply(run, RuntimeEvent::ResumeRollback) {
            Ok(()) => ResumeError::journal_append_failed_with_source(source),
            Err(rollback_error) => ResumeError::journal_append_failed_with_source(rollback_error),
        }
    }

    fn drive_recovered_run(&mut self, run: RunId) -> RuntimeResult<()> {
        match self.drive_run(run) {
            Ok(()) => Ok(()),
            Err(error) => {
                if !self.run_state_contains(run) {
                    self.discard_journal_sequence(run);
                }
                Err(error)
            }
        }
    }
}
