/// What a due timer resolves to once its authority is proven.
enum TimerFireDisposition {
    Fire(PendingTimer),
    FailWithoutSuccessor,
}

impl Shard {
    fn validate_timer_authority(
        &self,
        run: RunId,
        generation: u64,
        deadline: std::time::Instant,
        kind: PendingTimerKind,
    ) -> RuntimeResult<TimerFireDisposition> {
        let Some(current_timer) = self.pending_timer_get(run) else {
            return Err(RuntimeError::InvalidTimerFire);
        };
        let now = crate::shard::helpers::timer::monotonic_now();
        if !crate::shard::helpers::timer_fire::may_act(
            current_timer.matches_authority(generation, deadline, kind),
            current_timer.deadline.cmp(&now),
        ) {
            return Err(RuntimeError::InvalidTimerFire);
        }
        let state_ref = self.run_state_get(run).ok_or(RuntimeError::RunNotFound)?;
        if crate::shard::helpers::timer::wait_fire_without_successor(state_ref, current_timer) {
            // Replay refuses a step with no successor, so the due wait must
            // end the run once, durably, instead of staying the shard's head.
            return Ok(TimerFireDisposition::FailWithoutSuccessor);
        }
        crate::shard::helpers::validate_timer_fire(state_ref, current_timer)?;
        Ok(TimerFireDisposition::Fire(current_timer))
    }

    fn fail_wait_without_successor(&mut self, run: RunId) -> RuntimeResult<()> {
        self.fail_suspended_run(run, &[])
    }

    /// An unanswered ask fails the run. Its checkpoint lets a retry ask again.
    fn handle_ask_timeout(&mut self, run: RunId, step: StepIdx) -> RuntimeResult<()> {
        self.fail_suspended_run(run, &[RuntimeJournalEvent::AskTimedOut { run, step }])
    }

    /// Ends a run at the step its due timer suspended.
    fn fail_suspended_run(
        &mut self,
        run: RunId,
        prefix: &[RuntimeJournalEvent],
    ) -> RuntimeResult<()> {
        self.reserve_checked_out_run_slot(run)?;
        self.reserve_terminal_run_slot(run)?;
        let state = self
            .run_state_get(run)
            .cloned()
            .ok_or(RuntimeError::RunNotFound)?;
        let (failed, _within_budget) =
            self.commit_run_failure_within_budget(run, prefix, state.frame.pc(), &state)?;
        self.retire_failed_run(run, failed)?;
        self.apply(run, RuntimeEvent::Fail)
    }
}

impl Shard {
    pub(crate) fn ask_boundary_sequence(
        &self,
        run: RunId,
        preceding_events: usize,
    ) -> RuntimeResult<vb_storage::EventSeq> {
        let offset = u64::try_from(preceding_events)
            .map_err(|_| RuntimeError::from(vb_storage::JournalError::SequenceOverflow))?;
        self.journal_sequence_for(run)
            .get()
            .checked_add(offset)
            .map(vb_storage::EventSeq::new)
            .ok_or_else(|| RuntimeError::from(vb_storage::JournalError::SequenceOverflow))
    }

    pub(super) fn pending_timer_for_awaiting(
        &self,
        state: &RunState,
        step: StepIdx,
        kind: PendingTimerKind,
        generation: u64,
    ) -> PendingTimer {
        PendingTimer {
            step,
            kind,
            generation,
            deadline: awaiting_deadline(state, step),
        }
    }

    pub(super) fn scheduled_timer_generation(
        &self,
        run: RunId,
        preceding_events: usize,
    ) -> RuntimeResult<u64> {
        if self.journal.storage_journal().is_none() {
            return self
                .next_pending_timer_generation(run)
                .ok_or(RuntimeError::InvalidTimerFire);
        }
        let offset = u64::try_from(preceding_events)
            .map_err(|_| RuntimeError::from(vb_storage::JournalError::SequenceOverflow))?;
        let cursor = self.journal_sequence_for(run).get();
        crate::shard::timer_authority::journal_generation(cursor, offset)
            .ok_or_else(|| RuntimeError::from(vb_storage::JournalError::SequenceOverflow))
    }
}
