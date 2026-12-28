use crate::shard::history_room;
use crate::shard::helpers::run_order::{self, Phase};

impl Shard {
    pub(super) fn drive_one_pending_run(&mut self) -> RuntimeResult<()> {
        let Some(run) = self.next_pending_run() else {
            return Ok(());
        };
        let (run, state) = self
            .runs
            .shift_remove_entry(&run)
            .ok_or(RuntimeError::RunNotFound)?;
        let _previous = self.runs.insert(run, state);
        if self.end_run_without_history(run)? {
            return Ok(());
        }
        self.drive_run(run)
    }

    /// Fails a live run whose history has no room for one more piece of work. Its rows
    /// would outgrow what a start reads, and the run could then never be recovered.
    pub(in crate::shard) fn end_run_without_history(&mut self, run: RunId) -> RuntimeResult<bool> {
        if !self.run_state_contains(run) || self.history_has_room(run) {
            return Ok(false);
        }
        self.journal.write_out_queued()?;
        self.fail_command_run_on_journal_budget(run)?;
        Ok(true)
    }

    /// Whether the run may be served once more. Only a stored history has to be read again.
    pub(in crate::shard) fn history_has_room(&self, run: RunId) -> bool {
        if self.journal.storage_journal().is_none() {
            return true;
        }
        let evidence = EvidenceCollector::new().capacity();
        let batch = self.journal.batch_capacity().unwrap_or(evidence).min(evidence);
        let held = self.journal_sequence_for(run).get();
        u64::try_from(batch).is_ok_and(|batch| {
            history_room::may_serve(
                held,
                batch.saturating_add(history_room::ROWS_AROUND_A_DRIVE),
                history_room::ENDING_ROWS,
                vb_storage::MAX_RUN_EVENTS,
            )
        })
    }

    pub(crate) fn next_work(&self, now: std::time::Instant) -> Option<std::time::Instant> {
        if !self.command_queue.is_empty() || self.next_pending_run().is_some() {
            Some(now)
        } else {
            self.run_aggregate.next_timer_deadline()
        }
    }

    /// A run is ready when its runtime state says so. A suspended run is `Resumable` or
    /// `GateWaiting`, never `Running`, so the step state is no part of this: a run whose tick
    /// was cut short before a retry or a handler stands on a step that is not `Pending`, and
    /// skipping it would leave it active for ever with no error and no journal row.
    pub(super) fn next_pending_run(&self) -> Option<RunId> {
        self.active_runs_iter()
            .find_map(|(&run, _)| run_order::is_ready(self.run_phase(run)).then_some(run))
    }

    fn run_phase(&self, run: RunId) -> Phase {
        match self.runtime_state_get(run) {
            Some(RuntimeState::Initial) => Phase::New,
            Some(RuntimeState::Running) => Phase::Unfinished,
            _ => Phase::AtRest,
        }
    }

    fn gate_compat_run_start(&self, run: RunId) -> RuntimeResult<()> {
        match self.runtime_state_get(run) {
            Some(RuntimeState::Initial) | Some(RuntimeState::Resuming) => {}
            _ => return Ok(()),
        }
        let Some(journal) = self.journal.storage_journal() else {
            return Ok(());
        };
        vb_storage::compat::gate_run_start(&journal, run)
            .map(|_| ())
            .map_err(|error| RuntimeError::compat_gate_blocked(run, error))
    }
}
