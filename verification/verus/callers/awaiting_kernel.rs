const CALLS: [&str; 2] = ["awaiting_kernel::require_unfenced", "awaiting_kernel::prepare_awaiting_schedule"];

#[path = "crates/vb_runtime/src/shard/types/command_queue_migration.rs"]
mod command_queue_migration {
impl ShardCommandQueue {
    pub(crate) fn require_unfenced(&self) -> RuntimeResult<()> {
        if !crate::shard::awaiting_kernel::require_unfenced(self.migration.fenced) {
            return Err(migration_invariant("migration_queue_fenced"));
        }
        Ok(())
    }
}
}

#[path = "crates/vb_runtime/src/shard/lifecycle/chunk_005.rs"]
mod chunk_005 {
impl Shard {
    fn prepare_awaiting_schedule(
        &self,
        run: RunId,
        state: &RunState,
        step: StepIdx,
        kind: PendingTimerKind,
        register_timer: bool,
        journal_events: &mut Vec<RuntimeJournalEvent>,
    ) -> RuntimeResult<(Option<PendingTimer>, Option<vb_storage::EventSeq>)> {
        let ask = kind == PendingTimerKind::Ask;
        if !register_timer && !ask {
            return Ok((None, None));
        }
        let decision = crate::shard::awaiting_kernel::prepare_awaiting_schedule(
            register_timer,
            ask,
        );
        if decision.deadline && let Some(deadline) = self.awaiting_deadline_event(run, state, step) {
            Self::push_drive_journal_event(journal_events, deadline)?;
        }
        let boundary_seq = if decision.boundary {
            Some(self.ask_boundary_sequence(run, journal_events.len())?)
        } else {
            None
        };
        let timer = if decision.timer {
            let generation = self.scheduled_timer_generation(run, journal_events.len())?;
            Some(self.pending_timer_for_awaiting(state, step, kind, generation))
        } else {
            None
        };
        Self::push_drive_journal_event(journal_events, awaiting_schedule_event(run, step, kind))?;
        Ok((timer, boundary_seq))
    }
}
}
