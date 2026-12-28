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

    pub(crate) fn require_migration_source_unowned(
        &self,
        command: &ShardCommand,
    ) -> RuntimeResult<()> {
        if command.run_id().is_some_and(|run| {
            !crate::shard::helpers::run_place::is_free(self.run_places(run))
                || self.charged_quotas.contains_key(&run)
        }) {
            return Err(RuntimeError::UnsupportedOperation {
                operation: "migrate_source_run_owned",
            });
        }
        Ok(())
    }
}
