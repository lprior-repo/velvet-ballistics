const CALLS: [&str; 1] = ["recovery_store_kernel::decide"];

#[path = "crates/vb_runtime/src/shard/lifecycle/recovery_store.rs"]
mod recovery_store {
    pub(super) fn restore(
        checkpoint: Option<ValueStoreCheckpointV1>,
        frame: &RunFrame,
        workflow: &CompiledWorkflow,
        is_retry: bool,
    ) -> RuntimeResult<Option<ValueStore>> {
        match recovery_store_kernel::decide(checkpoint.is_some(), is_retry) {
            recovery_store_kernel::RestoreDecision::NoCheckpoint => return Ok(None),
            recovery_store_kernel::RestoreDecision::RejectRetry => {
                return Err(RuntimeError::InvalidRecoveryHydration);
            }
            recovery_store_kernel::RestoreDecision::Restore => {}
        }
        let Some(checkpoint) = checkpoint else {
            return Ok(None);
        };
        vb_core::root_bundle::validate_runtime_store(frame, &checkpoint, workflow)
            .map_err(|_| RuntimeError::InvalidRecoveryHydration)?;
        ValueStore::from_checkpoint_v1(checkpoint)
            .map(Some)
            .map_err(Into::into)
    }
}
