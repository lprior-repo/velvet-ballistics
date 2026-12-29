const CALLS: [&str; 1] = ["boundary_range::blocked"];

#[path = "crates/vb_runtime/src/recovery/full.rs"]
mod full {
    fn mark_pending_action_range(
        seed: &RecoveryFrameSeed,
        boundary: RecoveredRunBoundary,
        state: &mut vb_storage::recovery::RecoveryCannotResumeState,
    ) {
        let first = seed.summary.first_seq.get();
        let last = seed.summary.last_seq.get();
        let action = boundary
            .pending_action_ticket()
            .map(|t| t.event_seq().get());
        let ask = boundary
            .open_ask()
            .map(|a| a.boundary_seq().get())
            .or_else(|| boundary.timed_ask().map(|a| a.boundary_seq().get()));
        let timer = boundary.waiting_timer().map(|t| t.boundary_seq().get());
        state.pending_actions = boundary_range::blocked(state.pending_actions, action, first, last);
        state.pending_asks = boundary_range::blocked(state.pending_asks, ask, first, last);
        state.pending_timers = boundary_range::blocked(state.pending_timers, timer, first, last);
    }
}
