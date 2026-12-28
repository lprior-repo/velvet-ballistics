const CALLS: [&str; 1] = ["run_order::is_ready"];

#[path = "crates/vb_runtime/src/shard/lifecycle/chunk_006.rs"]
mod chunk_006 {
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
}
}
