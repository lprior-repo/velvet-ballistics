impl Shard {
    fn resolving_retry_timer(&self, run: RunId, state: &RunState) -> bool {
        use crate::shard::helpers::timer::{timed_step, timer_use};
        let step = state.frame.pc();
        let armed = self
            .pending_timer_get(run)
            .map(|timer| (timer.step.get(), timer_use(timer.kind)));
        state.workflow.node(step).is_some_and(|node| {
            crate::shard::boundary_kernel::resolves_retry(armed, step.get(), timed_step(node))
        })
    }

    fn append_retry_timer_resolution(
        &self,
        run: RunId,
        state: &RunState,
        events: &mut Vec<RuntimeJournalEvent>,
    ) -> RuntimeResult<()> {
        if self.resolving_retry_timer(run, state) {
            Self::push_drive_journal_event(
                events,
                RuntimeJournalEvent::WaitResolved {
                    run,
                    step: state.frame.pc(),
                },
            )?;
        }
        Ok(())
    }
    fn prepare_retry_timer(
        &mut self,
        run: RunId,
        preflight: &ActionFailurePreflight,
    ) -> RuntimeResult<Option<RetryTimerPlan>> {
        // Whose rule it is does not matter to a retry that waits.
        if retry_start(preflight, true) != Start::AfterWait {
            return Ok(None);
        }
        let state = self.run_state_get(run).ok_or(RuntimeError::RunNotFound)?;
        Self::validate_retry_timer_budget(state)?;
        let generation = self
            .journal_sequence_for(run)
            .get()
            .checked_add(1)
            .ok_or(RuntimeError::InvalidTimerFire)?;
        let mut timer = PendingTimer {
            step: preflight.ticket.step,
            kind: PendingTimerKind::Wait,
            generation,
            deadline: Self::retry_timer_deadline(preflight.delay_ms)?,
        };
        let event = self.retry_timer_event(run, preflight, timer)?;
        // Keep the journal sequence in the record for every journal backend.
        // A volatile delivery also has to survive local reuse of this run ID.
        timer.generation = self.scheduled_timer_generation(run, 0)?;
        timer.deadline = Self::scheduled_retry_deadline(&event)?;
        self.prepare_pending_timer(run, timer)?;
        Ok(Some(RetryTimerPlan { timer, event }))
    }

    fn pending_retry_timer(&self, run: RunId) -> bool {
        self.run_state_get(run)
            .is_some_and(|state| self.resolving_retry_timer(run, state))
    }

    fn handle_retry_timer(&mut self, run: RunId) -> RuntimeResult<()> {
        self.can_retry(run)?;
        let mut state = self.take_run_state(run)?;
        let rollback = state.clone();
        // Keep the due timer installed until its resolution and new ticket
        // commit together. On refusal the original suspension remains live.
        let mut evidence = EvidenceCollector::new();
        let result = self.drive_state(run, &mut state, self.step_budget_per_tick, &mut evidence);
        match self.apply_drive_result(run, state, result, &mut evidence) {
            Ok(()) => Ok(()),
            Err(DriveApplyFailure::BeforeCommit(error)) => {
                self.restore_run_state_after_drive_failure(run, rollback, error)
            }
            Err(DriveApplyFailure::AfterCommit(error)) => Err(error),
        }
    }
    fn validate_retry_timer_budget(state: &RunState) -> RuntimeResult<()> {
        let max_timers = state
            .admission
            .as_ref()
            .and_then(|admission| admission.budget())
            .map(|budget| budget.max_timer_entries);
        crate::shard::helpers::retry_rule::may_wait(max_timers)
            .then_some(())
            .ok_or(RuntimeError::UnsupportedOperation {
                operation: "retry_timer_budget",
            })
    }

    fn retry_timer_deadline(delay_ms: u64) -> RuntimeResult<std::time::Instant> {
        crate::shard::helpers::timer::monotonic_now()
            .checked_add(std::time::Duration::from_millis(delay_ms))
            .ok_or(RuntimeError::InvalidTimerFire)
    }

    fn scheduled_retry_deadline(event: &RuntimeJournalEvent) -> RuntimeResult<std::time::Instant> {
        let RuntimeJournalEvent::RetryTimerScheduled { timer, .. } = event else {
            return Err(RuntimeError::InvalidTimerFire);
        };
        retry_deadline(timer.deadline_unix_ms)
    }
}
