impl Shard {
    /// An explicit immediate retry whose batch exceeds the journal byte budget
    /// ends the run. `apply` runs last, as after every other drive failure.
    fn commit_immediate_retry_budget_failure(
        &mut self,
        run: RunId,
        preflight: &ActionFailurePreflight,
        code: vb_core::ActionFailureCode,
    ) -> RuntimeResult<()> {
        self.commit_terminal_action_failure(run, preflight, code)?;
        self.apply(run, RuntimeEvent::Fail)
    }
}
