const CALLS: [&str; 3] = ["queue_depth::tighter", "queue_depth::one_more", "queue_depth::one_less"];

#[path = "crates/vb_runtime/src/shard/types/command_queue_quota.rs"]
mod command_queue_quota {
impl PendingQueueIndexes<'_> {
    fn remove_pending(&mut self, run: RunId) {
        let Some(count) = self.pending.get_mut(&run) else {
            return;
        };
        if let Some(left) = super::queue_depth::one_less(*count) {
            *count = left;
        } else {
            let _removed = self.pending.swap_remove(&run);
            let _removed = self.admitted.swap_remove(&run);
        }
    }

    fn remove_submission(&mut self, run: RunId) {
        let Some(count) = self.submissions.get_mut(&run) else {
            return;
        };
        if let Some(left) = super::queue_depth::one_less(*count) {
            *count = left;
        } else {
            let _removed = self.submissions.swap_remove(&run);
        }
    }

    fn next_pending(
        &self,
        run: Option<RunId>,
        limit: Option<u32>,
        submit_depth: Option<(RunId, u32)>,
    ) -> RuntimeResult<Option<(RunId, u32)>> {
        let Some(run) = run else {
            return Ok(None);
        };
        let limit = self.effective_limit(run, limit, submit_depth);
        let pending = self.pending.get(&run).copied().unwrap_or(0);
        super::queue_depth::one_more(pending, limit)
            .map(|count| Some((run, count)))
            .ok_or(crate::RuntimeError::PerRunQueueDepthExceeded {
                run,
                pending,
                limit: limit.unwrap_or(pending),
            })
    }

    fn effective_limit(
        &self,
        run: RunId,
        limit: Option<u32>,
        submit_depth: Option<(RunId, u32)>,
    ) -> Option<u32> {
        let recorded = self.admitted.get(&run).copied();
        let submitted = submit_depth.map(|(_, depth)| depth);
        super::queue_depth::tighter(super::queue_depth::tighter(limit, recorded), submitted)
    }

    fn next_submission(&self, submit_run: Option<RunId>) -> RuntimeResult<Option<(RunId, u32)>> {
        let Some(run) = submit_run else {
            return Ok(None);
        };
        let current = self.submissions.get(&run).copied().unwrap_or(0);
        super::queue_depth::one_more(current, None)
            .map(|count| Some((run, count)))
            .ok_or(crate::RuntimeError::PerRunQueueDepthExceeded {
                run,
                pending: u32::MAX,
                limit: u32::MAX,
            })
    }

    fn next_admitted_depth(
        &self,
        run: Option<RunId>,
        limit: Option<u32>,
        submit_depth: Option<(RunId, u32)>,
    ) -> Option<(RunId, u32)> {
        let run = run?;
        self.effective_limit(run, limit, submit_depth)
            .map(|depth| (run, depth))
    }

}
}

#[path = "crates/vb_runtime/src/shard/impl_parts/chunk_001/queue.rs"]
mod queue {
impl Shard {
    pub(crate) fn enqueue_owned_activation(
        &self,
        run: vb_core::RunId,
        source: vb_core::WorkflowDigest,
        verified: crate::shard::lifecycle::owned_activation::VerifiedOwnedQueueDepth,
    ) -> RuntimeResult<()> {
        if !verified.matches(run, source) {
            return Err(RuntimeError::UnsupportedOperation {
                operation: "owned_activation_queue_authority_mismatch",
            });
        }
        let command = ShardCommand::ActivateOwnedSubmission {
            run,
            expected_source_digest: source,
        };
        let limit = crate::shard::queue_depth::tighter(
            self.active_run_queue_depth(&command),
            verified.depth(),
        );
        self.command_queue
            .enqueue_with_reservation(command, limit, None, Some(&self.quota))
    }

    fn admitted_queue_depth(&self, cmd: &ShardCommand) -> RuntimeResult<Option<u32>> {
        match cmd {
            ShardCommand::Submit { workflow, .. }
            | ShardCommand::SubmitWithLifetimeCap { workflow, .. }
            | ShardCommand::SubmitPrePersisted { workflow, .. }
            | ShardCommand::SubmitWithInputs { workflow, .. }
            | ShardCommand::SubmitWithContracts { workflow, .. }
            | ShardCommand::SubmitWithInputsAndContracts { workflow, .. }
            | ShardCommand::SubmitTenantScoped { workflow, .. }
            | ShardCommand::SubmitTenantWithInputsAndContracts { workflow, .. } => {
                self.workflow_queue_depth(cmd, workflow)
            }
            ShardCommand::Recover { command } => Ok(crate::shard::queue_depth::tighter(
                self.active_run_queue_depth(cmd),
                command.admitted_queue_depth(),
            )),
            _ => Ok(self.active_run_queue_depth(cmd)),
        }
    }

}
}

#[path = "crates/vb_runtime/src/shard/impl_parts/chunk_001/migration_preflight.rs"]
mod migration_preflight {
impl Shard {
    pub(crate) fn preflight_migration_command(
        &self,
        command: &ShardCommand,
    ) -> RuntimeResult<Option<u32>> {
        if self.control.shutting_down {
            return Err(RuntimeError::ShutdownInProgress);
        }
        if let ShardCommand::ActivateOwnedSubmission {
            run,
            expected_source_digest,
        } = command
        {
            let verified = self.preflight_owned_activation(*run, *expected_source_digest)?;
            if !verified.matches(*run, *expected_source_digest) {
                return Err(RuntimeError::UnsupportedOperation {
                    operation: "owned_activation_queue_authority_mismatch",
                });
            }
            return Ok(crate::shard::queue_depth::tighter(
                self.active_run_queue_depth(command),
                verified.depth(),
            ));
        }
        self.prepare_submission_inputs(command)?;
        self.probe_submission_journal(command)?;
        self.admitted_queue_depth(command)
    }

}
}
