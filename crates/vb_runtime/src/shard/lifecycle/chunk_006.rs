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

    fn next_pending_run(&self) -> Option<RunId> {
        self.active_runs_iter().find_map(|(&run, state)| {
            let step = state.frame.pc();
            let step_state = state.frame.step_state(step);
            let pending = step_state == Ok(vb_core::StepState::Pending);
            let rearmable_body = step_state == Ok(vb_core::StepState::Succeeded)
                && crate::engine::drive::transitions::concurrent_foreach_body_owner(
                    &state.workflow,
                    step,
                )
                .is_some();
            (matches!(
                self.runtime_state_get(run),
                Some(RuntimeState::Initial | RuntimeState::Running)
            ) && (pending || rearmable_body))
                .then_some(run)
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
