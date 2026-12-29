/// What a loop around the engine needs to know between two ticks.
impl Runtime {
    pub fn record_command_outcome(
        &mut self,
        run: RunId,
        ticket: Option<u64>,
        outcome: crate::queries::CommandOutcome,
    ) {
        if let Ok(shard) = self.shard_for_mut(run) {
            shard
                .trace_ring_mut()
                .outcomes
                .record(crate::queries::OutcomeKey { run, ticket }, outcome);
        }
    }

    #[must_use]
    pub fn command_outcome(
        &self,
        run: RunId,
        ticket: Option<u64>,
    ) -> crate::queries::CommandOutcome {
        self.shard_for(run)
            .map_or(crate::queries::CommandOutcome::Unknown, |shard| {
                shard
                    .trace_ring()
                    .outcomes
                    .lookup(crate::queries::OutcomeKey { run, ticket })
            })
    }

    /// Scope the frame correlation to this socket delivery only.
    pub fn with_delivery_ticket<T>(
        &mut self,
        ticket: u64,
        deliver: impl FnOnce(&mut Self) -> T,
    ) -> T {
        let previous = self.queries.ticket.replace(ticket);
        let reply = deliver(self);
        self.queries.ticket = previous;
        reply
    }

    pub fn record_acceptance(&mut self, run: RunId, ticket: u64, cancel: bool) {
        use crate::queries::CommandOutcome;
        let already_over = cancel
            && self.shard_for(run).is_ok_and(|shard| {
                matches!(
                    shard.cancel_request(run),
                    crate::shard::CancelRequest::AlreadyOver
                )
            });
        let state = if already_over {
            CommandOutcome::Applied
        } else {
            CommandOutcome::Queued
        };
        self.record_command_outcome(run, Some(ticket), state);
    }

    pub fn register_waiting_run(&mut self, run: RunId, reason: String) -> RuntimeResult<()> {
        if !self.queries.set_aside.register_waiting(run, reason) {
            return Err(RuntimeError::UnsupportedOperation {
                operation: "waiting_run_index_mismatch",
            });
        }
        Ok(())
    }

    #[must_use]
    pub fn waiting_count(&self) -> u64 {
        self.queries.set_aside.waiting_count()
    }

    pub fn set_aside_run(&mut self, run: RunId, reason: String) {
        self.queries.set_aside.record(run, reason);
    }

    pub fn remove_set_aside_run(&mut self, run: RunId) {
        self.queries.set_aside.remove(run);
    }

    #[must_use]
    pub fn list_set_aside(
        &self,
        from_run: RunId,
        limit: u32,
    ) -> (Vec<crate::queries::SetAsideRecord>, bool, u64) {
        let (entries, more) = self.queries.set_aside.page(from_run, limit);
        (entries, more, self.queries.set_aside.total())
    }

    #[must_use]
    pub fn trace_dropped(&self) -> u64 {
        self.shards
            .iter()
            .map(|shard| shard.trace_ring().dropped())
            .fold(0, u64::saturating_add)
    }

    /// The earliest moment a tick has something to do: `now` while a command or
    /// a run is ready, else the deadline of the next timer.
    #[must_use]
    pub fn next_work(&self, now: std::time::Instant) -> Option<std::time::Instant> {
        self.shards
            .iter()
            .filter_map(|shard| shard.next_work(now))
            .min()
    }

    /// Events of `run`, oldest first, each with the number it was recorded under. It
    /// belongs to the event for as long as the server runs.
    pub fn numbered_events(&self, run: RunId) -> RuntimeResult<Vec<(u64, TraceEvent)>> {
        Ok(self.shard_for_run(run)?.trace_ring().numbered(run))
    }

    /// The latest accepted command that was dropped since the last call.
    pub fn take_dropped_command(&mut self) -> Option<crate::trace::DroppedCommand> {
        self.shards
            .iter_mut()
            .find_map(|shard| shard.trace_ring_mut().take_dropped_command())
    }
}
