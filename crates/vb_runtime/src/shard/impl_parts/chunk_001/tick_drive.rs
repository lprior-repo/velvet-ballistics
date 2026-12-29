use crate::shard::turn::{PATIENCE, Waiting, WorkClass, next_class, passed_after};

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

    /// Number of budgeted lifetime sweeps deferred because wall time was unavailable.
    #[must_use]
    pub fn deferred_lifetime_scans(&self) -> u64 {
        self.control.deferred_lifetime_scans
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

    /// Serves one piece of waiting work. No kind of work can keep another one from
    /// being served: `next_class` bounds how often each gives way.
    fn tick_inner(&mut self) -> RuntimeResult<bool> {
        self.command_queue.require_unfenced()?;
        if self.control.shutting_down {
            return Ok(false);
        }

        self.expire_overdue_run_lifetime()?;

        let due = self.due_timer();
        let waiting = Waiting {
            command: !self.command_queue.is_empty(),
            timer: due.is_some(),
            run: self.next_pending_run().is_some(),
        };
        let class = next_class(self.control.passed, waiting, PATIENCE);
        self.control.passed = passed_after(self.control.passed, waiting, class);
        match class {
            Some(WorkClass::Command) => self.serve_command(),
            Some(WorkClass::Timer) => self.serve_due_timer().map(|()| true),
            Some(WorkClass::Run) => self.drive_one_pending_run().map(|()| true),
            None => Ok(true),
        }
    }

    fn due_timer(&self) -> Option<crate::shard::timer_wheel::TimerEntry> {
        self.run_aggregate
            .pending_timer_due_peek(crate::shard::helpers::timer::monotonic_now())
    }

    fn serve_due_timer(&mut self) -> RuntimeResult<()> {
        let Some(timer) = self.due_timer() else {
            return Ok(());
        };
        if self.end_run_without_history(timer.run)? {
            return Ok(());
        }
        self.handle_timer(timer.run, timer.generation, timer.deadline, timer.kind)
    }

    /// Runs the oldest queued command and nothing else.
    fn serve_command(&mut self) -> RuntimeResult<bool> {
        let Some(queued) = self.command_queue.pop_queued() else {
            return Ok(true);
        };
        let pending_run = queued.command.run_id();
        self.ledger.pending_quota_reservation = queued
            .quota
            .zip(pending_run)
            .map(|(reservation, run)| (run, reservation));
        let cmd = queued.command;
        let submit_run = submission_run(&cmd);
        if let Some((run, ticket)) = pending_run.zip(queued.ticket) {
            self.trace_ring.begin_delivery(run, ticket);
        }
        let result = self
            .make_history_room_for(&cmd)
            .and_then(|()| self.dispatch_command(cmd));
        if queued.ticket.is_some() {
            self.trace_ring.finish_delivery(result.is_ok());
        }
        self.finish_queued_quota(submit_run, result)
    }

    /// A run without room for the command ends first, and the command then meets a run that
    /// is over. A command that only ends or reads its run needs no such room.
    fn make_history_room_for(&mut self, cmd: &ShardCommand) -> RuntimeResult<()> {
        let ends_or_reads = matches!(
            cmd,
            ShardCommand::Cancel { .. }
                | ShardCommand::IpcCancel { .. }
                | ShardCommand::Kill { .. }
                | ShardCommand::Inspect { .. }
        );
        match cmd.run_id() {
            Some(run) if !ends_or_reads => self.end_run_without_history(run).map(|_| ()),
            _ => Ok(()),
        }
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
