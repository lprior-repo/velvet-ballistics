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

    fn next_pending_run(&self) -> Option<RunId> {
        self.active_runs_iter().find_map(|(&run, state)| {
            (matches!(
                self.runtime_state_get(run),
                Some(RuntimeState::Initial | RuntimeState::Running)
            ) && Self::next_step_can_start(state))
            .then_some(run)
        })
    }

    fn next_step_can_start(state: &RunState) -> bool {
        let step = state.frame.pc();
        state.frame.step_state(step).is_ok_and(|step_state| {
            next_step::can_start(
                step_state,
                step_state == vb_core::StepState::Succeeded
                    && crate::engine::drive::transitions::concurrent_foreach_body_owner(
                        &state.workflow,
                        step,
                    )
                    .is_some(),
            )
        })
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
