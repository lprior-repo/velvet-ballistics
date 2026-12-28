/// What a loop around the engine needs to know between two ticks.
impl Runtime {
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
