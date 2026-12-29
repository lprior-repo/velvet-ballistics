/// What a loop around the engine needs to know between two ticks.
impl Runtime {
    pub fn record_command_outcome(
        &mut self,
        run: RunId,
        ticket: Option<u64>,
        outcome: crate::queries::CommandOutcome,
    ) {
        self.queries
            .outcomes
            .record(crate::queries::OutcomeKey { run, ticket }, outcome);
    }

    #[must_use]
    pub fn command_outcome(
        &self,
        run: RunId,
        ticket: Option<u64>,
    ) -> crate::queries::CommandOutcome {
        self.queries
            .outcomes
            .lookup(crate::queries::OutcomeKey { run, ticket })
    }

    pub fn set_waiting_count(&mut self, count: usize) {
        self.queries.waiting = u64::try_from(count).unwrap_or(u64::MAX);
    }

    #[must_use]
    pub fn waiting_count(&self) -> u64 {
        self.queries.waiting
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
