const CALLS: [&str; 3] = ["awaiting_kernel::require_unfenced", "awaiting_kernel::prepare_awaiting_schedule", "awaiting_kernel::record_timer_ask_boundary"];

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
        self.finish_awaiting_schedule(run, state, step, kind, decision, journal_events)
    }

    // Both sequence numbers use the journal length after any deadline, before the schedule.
    fn finish_awaiting_schedule(
        &self,
        run: RunId,
        state: &RunState,
        step: StepIdx,
        kind: PendingTimerKind,
        decision: crate::shard::awaiting_kernel::AwaitingScheduleDecision,
        journal_events: &mut Vec<RuntimeJournalEvent>,
    ) -> RuntimeResult<(Option<PendingTimer>, Option<vb_storage::EventSeq>)> {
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

#[path = "crates/vb_runtime/src/shard/lifecycle/chunk_005_helpers.rs"]
mod chunk_005_helpers {
impl Shard {
    fn record_timer_ask_boundary(
        &mut self,
        run: RunId,
        state: &RunState,
        sequence: Option<vb_storage::EventSeq>,
    ) {
        if let Some(boundary_seq) = sequence.filter(|_| {
            crate::shard::awaiting_kernel::record_timer_ask_boundary(
                sequence.map(vb_storage::EventSeq::get),
            )
        }) {
            self.record_pending_ask_authority(run, state.frame.pc(), boundary_seq);
        }
    }
}
}
