use super::Runtime;
use crate::{RuntimeError, RuntimeResult};
use vb_core::{RunId, RuntimePolicy, WorkflowDigest};

impl Runtime {
    pub fn activate_owned_submission(
        &self,
        run: RunId,
        expected_source_digest: WorkflowDigest,
    ) -> RuntimeResult<()> {
        if self.policy != RuntimePolicy::Strict {
            return Err(RuntimeError::UnsupportedOperation {
                operation: "owned_activation_strict_only",
            });
        }
        if self.journal.durability_profile() != Some(vb_storage::DurabilityProfile::Strict) {
            return Err(RuntimeError::UnsupportedOperation {
                operation: "owned_activation_requires_strict_journal",
            });
        }
        self.journal.probe()?;
        match self.shard_for_run(run) {
            Ok(_) => return Err(RuntimeError::RunAlreadyExists),
            Err(RuntimeError::RunNotFound) => {}
            Err(error) => return Err(error),
        }
        let shard = self.shard_for(run)?;
        let verified = shard.preflight_owned_activation(run, expected_source_digest)?;
        shard.enqueue_owned_activation(run, expected_source_digest, verified)
    }
}

impl Runtime {
    /// Keep the result of `run` when it finishes. Call this before the run is driven.
    /// Each shard keeps one result at a time.
    pub fn watch_result(&mut self, run: RunId) -> RuntimeResult<()> {
        if self.shard_for_mut(run)?.control.result_watch.begin(run) {
            return Ok(());
        }
        Err(RuntimeError::UnsupportedOperation {
            operation: "watch_result_busy",
        })
    }

    /// The result of a watched run, once. Nothing while the run is active. Asking when it
    /// is not active ends the watch, also when it failed, was stopped or never started.
    pub fn take_result(
        &mut self,
        run: RunId,
    ) -> RuntimeResult<Option<crate::runtime::FinishedResult>> {
        let shard = self.shard_for_mut(run)?;
        if shard.run_state_get(run).is_some() {
            return Ok(None);
        }
        let watch = &mut shard.control.result_watch;
        let result = watch.take(run);
        watch.abandon(run);
        Ok(result)
    }

    pub fn inspect_run_state(&self, run: RunId) -> RuntimeResult<&crate::shard::types::RunState> {
        self.shard_for_run(run)?
            .run_state_get(run)
            .ok_or(RuntimeError::RunNotFound)
    }
}
