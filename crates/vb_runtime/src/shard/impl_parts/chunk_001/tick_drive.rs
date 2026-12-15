impl Shard {
    pub fn advance_clock_to(&mut self, new_tick: TimerTick) -> RuntimeResult<()> {
        if new_tick < self.control.current_tick {
            return Err(RuntimeError::InvalidTimerFire);
        }
        self.control.current_tick = new_tick;
        Ok(())
    }

    #[must_use]
    pub fn current_tick(&self) -> TimerTick {
        self.control.current_tick
    }

    #[must_use]
    pub fn next_pending_timer_generation(&self, run: RunId) -> Option<u64> {
        let current = self
            .pending_timer_get(run)
            .map_or(0, |timer| timer.generation);
        crate::shard::timer_authority::next_generation(
            current,
            self.run_aggregate.retired_generation(run),
        )
        .filter(|next| *next <= self.run_aggregate.generation_limit())
    }

    #[must_use]
    pub fn frame_pool_metrics(&self) -> (usize, usize) {
        let mut free = 0usize;
        let mut total = 0usize;
        for pool in self.frame_pools.values() {
            free = free.saturating_add(pool.available());
            total = total.saturating_add(pool.capacity());
        }
        (free, total)
    }

    pub fn tick(&mut self) -> RuntimeResult<bool> {
        self.control.completion_capture.reset();
        self.tick_inner()
    }

    pub(crate) fn tick_observed(
        &mut self,
    ) -> (
        RuntimeResult<bool>,
        crate::runtime::completion_observation::CompletionObservationSlot,
    ) {
        self.control.completion_capture.reset();
        self.control.completion_capture.enabled = true;
        let mut guard = CompletionCaptureGuard { shard: self };
        guard.tick()
    }

    fn drive_one_ready_run(&mut self) -> RuntimeResult<()> {
        let now = crate::shard::helpers::timer::monotonic_now();
        let Some(timer) = self.run_aggregate.pending_timer_due_peek(now) else {
            return self.drive_one_pending_run();
        };
        self.handle_timer(timer.run, timer.generation, timer.deadline, timer.kind)
    }

    fn tick_inner(&mut self) -> RuntimeResult<bool> {
        self.command_queue.require_unfenced()?;
        if self.control.shutting_down {
            return Ok(false);
        }

        self.expire_overdue_run_lifetime()?;

        let Some(queued) = self.command_queue.pop_queued() else {
            self.drive_one_ready_run()?;
            return Ok(true);
        };
        let pending_run = queued.command.run_id();
        self.ledger.pending_quota_reservation = queued
            .quota
            .zip(pending_run)
            .map(|(reservation, run)| (run, reservation));
        let cmd = queued.command;
        let submit_run = submission_run(&cmd);
        let result = self.dispatch_command(cmd);
        self.finish_queued_quota(submit_run, result)
    }

    fn runtime_action_failure_error(error: RuntimeError) -> RuntimeError {
        match error {
            RuntimeError::RunNotFound => RuntimeError::InvalidActionCompletion,
            other => other,
        }
    }

    #[must_use]
    pub const fn counters(&self) -> &ShardCounters {
        &self.counters
    }
}
