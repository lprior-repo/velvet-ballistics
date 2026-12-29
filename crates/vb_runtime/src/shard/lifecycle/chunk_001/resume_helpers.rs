impl Shard {
    fn restore_recovered_timer(
        &mut self,
        run: RunId,
        boundary: crate::recovery::RecoveredTimerSuspension,
        kind: PendingTimerKind,
    ) -> RuntimeResult<()> {
        let step = boundary.step();
        let deadline = match self.run_state_get(run) {
            Some(state) => recovered_awaiting_deadline(state, step, boundary.deadline_unix_ms()),
            None => return Err(RuntimeError::RunNotFound),
        };
        let boundary_seq = boundary.boundary_seq();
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
        if !crate::shard::validate_run_exists_kernel::validate_run_exists(
            self.run_state_contains(run),
        ) {
            return Err(ResumeError::RunIdNotFound { run_id: run });
        }
        Ok(())
    }

    fn get_runtime_state_or_running(&self, run: RunId) -> RuntimeState {
        self.runtime_state_get(run).unwrap_or(RuntimeState::Running)
    }

    /// A wait or an ask that is armed. Driving it again would journal a second start
    /// and replace its authority. A pending action is different: its drive returns the
    /// same ticket, so a resume is recorded and changes nothing else.
    fn has_live_suspension(&self, run: RunId) -> bool {
        crate::shard::has_live_suspension_kernel::has_live_suspension(
            self.pending_timer_get(run).is_some(),
            self.current_pending_ask_ticket(run).is_some(),
        )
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

    /// A start drives the run before any tick asks whether its history has room.
    fn drive_recovered_run(&mut self, run: RunId) -> RuntimeResult<()> {
        if self.end_run_without_history(run)? {
            return Ok(());
        }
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
