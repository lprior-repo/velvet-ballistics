impl Shard {
    /// Drops what a refused recovery left behind. The journal is not touched:
    /// the run is still there, and no other run may notice that it was tried.
    pub(crate) fn forget_refused_run(&mut self, run: RunId) -> RuntimeResult<()> {
        if self.terminal_runs_contains(run) {
            return Ok(());
        }
        self.checked_out_run_remove(run);
        if let Some(state) = self.run_state_remove(run) {
            self.release_frame(state.frame);
        }
        self.runtime_state_remove(run);
        let _removed_timer = self.pending_timer_remove(run);
        let _removed_action = self.pending_action_remove(run);
        self.clear_pending_ask_authority(run);
        self.retire_run_gates(run);
        self.discard_journal_sequence(run);
        self.clear_executed_step_accounting(run);
        self.fencing_tokens.remove(run);
        self.release_admission_quota(run)
    }
}
