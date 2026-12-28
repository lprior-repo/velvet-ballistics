const CALLS: [&str; 2] = [
    "has_live_suspension_kernel::has_live_suspension",
    "validate_run_exists_kernel::validate_run_exists",
];

#[path = "crates/vb_runtime/src/shard/lifecycle/chunk_001/resume_helpers.rs"]
mod resume_helpers {
impl Shard {
    fn validate_run_exists(&self, run: RunId) -> Result<(), ResumeError> {
        if !crate::shard::validate_run_exists_kernel::validate_run_exists(
            self.run_state_contains(run),
        ) { return Err(ResumeError::RunIdNotFound { run_id: run }); }
        Ok(())
    }
    fn has_live_suspension(&self, run: RunId) -> bool {
        crate::shard::has_live_suspension_kernel::has_live_suspension(
            self.pending_timer_get(run).is_some(),
            self.current_pending_ask_ticket(run).is_some(),
        )
    }
}
}
