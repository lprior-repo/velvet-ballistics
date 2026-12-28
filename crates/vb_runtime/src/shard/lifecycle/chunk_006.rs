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
        self.drive_run(run)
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
