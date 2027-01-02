enum StopCommand {
    Cancel(Option<String>),
    Kill,
}

impl Shard {
    pub(crate) fn handle_timer(
        &mut self,
        run: RunId,
        generation: u64,
        deadline: std::time::Instant,
        kind: PendingTimerKind,
    ) -> RuntimeResult<()> {
        let current_timer = match self.validate_timer_authority(run, generation, deadline, kind)? {
            TimerFireDisposition::Fire(timer) => timer,
            TimerFireDisposition::FailWithoutSuccessor => {
                return self.fail_wait_without_successor(run);
            }
        };
        if kind == PendingTimerKind::Ask {
            return self.handle_ask_timeout(run, current_timer.step);
        }
        if self.pending_retry_timer(run) {
            return self.handle_retry_timer(run);
        }
        self.reserve_checked_out_run_slot(run)?;
        let resolved = RuntimeJournalEvent::WaitResolved {
            run,
            step: current_timer.step,
        };
        if self.append_command_journal_events(run, [resolved])? {
            return self.fail_command_run_on_journal_budget(run);
        }
        let state = self.take_run_state(run)?;
        self.drive_resolved_timer(run, state)
    }

    fn drive_resolved_timer(&mut self, run: RunId, mut state: RunState) -> RuntimeResult<()> {
        let timer = match self.pending_timer_remove(run) {
            Some(timer) => timer,
            None => {
                self.run_state_insert(run, state)?;
                return Err(RuntimeError::InvalidTimerFire);
            }
        };
        crate::shard::helpers::advance_after_timer_fire(&mut state, timer)?;
        let rollback_state = state.clone();
        let mut evidence = EvidenceCollector::new();
        let result = self.drive_state(run, &mut state, self.step_budget_per_tick, &mut evidence);
        let applied = self.apply_drive_result(run, state, result, &mut evidence);
        self.after_drive(run, rollback_state, applied)
    }

    pub(crate) fn handle_cancel(
        &mut self,
        run: RunId,
        reason: Option<String>,
    ) -> RuntimeResult<()> {
        self.stop_run(run, StopCommand::Cancel(reason))
    }

    pub(crate) fn handle_kill(&mut self, run: RunId, _reason: Option<String>) -> RuntimeResult<()> {
        self.stop_run(run, StopCommand::Kill)
    }

    fn stop_run(&mut self, run: RunId, command: StopCommand) -> RuntimeResult<()> {
        let live = self.run_state_contains(run);
        match terminal::decide(live, !live && self.terminal_runs_contains(run)) {
            terminal::Decision::Missing => return Err(RuntimeError::RunNotFound),
            terminal::Decision::AlreadyTerminal => {
                self.discard_journal_sequence(run);
                return Ok(());
            }
            terminal::Decision::Commit => self.reserve_cancel_kill_terminalization(run)?,
        }
        let attempt = self
            .run_state_get(run)
            .map(|state| state.run_attempt.get())
            .ok_or(RuntimeError::RunNotFound)?;
        let trace = match command {
            StopCommand::Cancel(reason) => {
                self.append_cancel_terminal_events(run, reason, attempt)?;
                TraceEvent::RunCancelled { run }
            }
            StopCommand::Kill => {
                self.append_kill_terminal_events(run, attempt)?;
                TraceEvent::RunKilled { run }
            }
        };
        self.finish_stopped_run(run, trace)
    }

    fn finish_stopped_run(&mut self, run: RunId, trace: TraceEvent) -> RuntimeResult<()> {
        self.checked_out_run_insert(run)?;
        self.control.result_watch.abandon(run);
        self.clear_pending_ask_authority(run);
        self.retire_run_gates(run);
        let _removed_timer = self.pending_timer_remove(run);
        let Some(state) = self.run_state_remove(run) else {
            self.checked_out_run_remove(run);
            return Err(RuntimeError::RunNotFound);
        };
        // A refused failure append can restore a frame ahead of the last keep.
        self.add_executed_step_delta(run, state.frame.executed());
        self.release_state_quota(run)?;
        self.release_frame(state.frame);
        self.terminal_runs_insert(run)?;
        self.runtime_state_remove(run);
        self.counters.inc_failed();
        self.trace_ring.push(trace);
        self.clear_executed_step_accounting(run);
        self.fencing_tokens.remove(run);
        self.discard_journal_sequence(run);
        Ok(())
    }

    pub(crate) fn handle_inspect(&mut self, run: RunId, correlation: u64) {
        self.control.inspect_response = Some(self.snapshot_run(run, correlation));
    }

    fn drive_run(&mut self, run: RunId) -> RuntimeResult<()> {
        self.gate_compat_run_start(run)?;
        let mut state = self.take_run_state(run)?;
        let rollback_state = state.clone();
        let mut evidence = EvidenceCollector::new();
        let result = self.drive_state(run, &mut state, self.step_budget_per_tick, &mut evidence);
        let applied = self.apply_drive_result(run, state, result, &mut evidence);
        self.after_drive(run, rollback_state, applied)
    }

    /// Puts the run back when its drive changed nothing.
    fn after_drive(
        &mut self,
        run: RunId,
        before: RunState,
        applied: Result<(), DriveApplyFailure>,
    ) -> RuntimeResult<()> {
        match applied {
            Ok(()) => Ok(()),
            Err(DriveApplyFailure::BeforeCommit(error)) => {
                self.restore_run_state_after_drive_failure(run, before, error)
            }
            Err(DriveApplyFailure::AfterCommit(error)) => Err(error),
            // Only the batch of a handled failure says so, and `commit_handled_failure` applies it.
            Err(DriveApplyFailure::FailureWithoutRoom) => self
                .restore_run_state_after_drive_failure(
                    run,
                    before,
                    RuntimeError::UnsupportedOperation {
                        operation: "failure_without_room",
                    },
                ),
        }
    }

    fn restore_run_state_after_drive_failure(
        &mut self,
        run: RunId,
        state: RunState,
        error: RuntimeError,
    ) -> RuntimeResult<()> {
        if let Err(rollback) = self.run_state_insert(run, state) {
            return Err(RuntimeError::rollback_failed("drive_run", error, rollback));
        }
        if let Err(rollback) = self.apply(run, RuntimeEvent::ResumeRollback) {
            return Err(RuntimeError::rollback_failed(
                "drive_run_runtime_state",
                error,
                rollback,
            ));
        }
        Err(error)
    }

    fn take_run_state(&mut self, run: RunId) -> RuntimeResult<RunState> {
        if !self.run_state_contains(run) {
            return Err(RuntimeError::RunNotFound);
        }
        self.checked_out_run_insert(run)?;
        match self.run_state_remove(run) {
            Some(state) => Ok(state),
            None => {
                self.checked_out_run_remove(run);
                Err(RuntimeError::RunNotFound)
            }
        }
    }
}
