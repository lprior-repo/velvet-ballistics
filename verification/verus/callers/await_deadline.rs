const CALLS: [&str; 2] = ["await_deadline::remaining_ms", "await_deadline::due_at"];

#[path = "crates/vb_runtime/src/shard/lifecycle/chunk_005_prepare.rs"]
mod chunk_005_prepare {
fn recovered_awaiting_deadline(
    state: &RunState,
    step: StepIdx,
    deadline_unix_ms: Option<u64>,
) -> std::time::Instant {
    let (Some(deadline), Some(wall)) = (
        deadline_unix_ms,
        crate::shard::helpers::wall_clock_millis_since_epoch(),
    ) else {
        return awaiting_deadline(state, step);
    };
    let full = awaiting_full_millis(state, step);
    let left = crate::shard::await_deadline::remaining_ms(wall, deadline, full);
    saturating_await_deadline(
        crate::shard::helpers::timer::monotonic_now(),
        std::time::Duration::from_millis(left),
    )
}

impl Shard {
    pub(crate) fn awaiting_deadline_event(
        &self,
        run: RunId,
        state: &RunState,
        step: StepIdx,
    ) -> Option<RuntimeJournalEvent> {
        self.journal.storage_journal()?;
        let now = crate::shard::helpers::wall_clock_millis_since_epoch()?;
        let full = awaiting_full_millis(state, step);
        Some(RuntimeJournalEvent::SuspensionDeadline {
            run,
            step,
            deadline_unix_ms: crate::shard::await_deadline::due_at(now, full),
        })
    }
}
}
