impl Runtime {
    pub fn cancel_run(&self, run: RunId) -> RuntimeResult<()> {
        let shard = self.shard_for(run)?;
        shard.enqueue(ShardCommand::Cancel { run, reason: None })
    }

    pub fn kill_run(&self, run: RunId) -> RuntimeResult<()> {
        let shard = self.shard_for(run)?;
        shard.enqueue(ShardCommand::Kill { run, reason: None })
    }

    pub fn resume_run(&self, run: RunId) -> RuntimeResult<()> {
        let shard = self.shard_for(run)?;
        shard.enqueue(ShardCommand::Resume { run })
    }
    pub fn recover_and_resume(&self, run: RunId) -> RuntimeResult<()> {
        match self.recover_product(run)? {
            crate::recovery::RuntimeRecoveryProduct::Resumable(product) => {
                self.enqueue_recovered_product(*product)
            }
            other => Err(Self::rejected_recovery_product_error(other)),
        }
    }

    pub fn recover_retry(
        &self,
        run: RunId,
        checkpoint: crate::run_checkpoint::RunCheckpointV1,
        next_seq: vb_storage::EventSeq,
    ) -> RuntimeResult<()> {
        if checkpoint.run_id != run {
            return Err(RuntimeError::Recovery {
                error: "retry checkpoint run identity mismatch".to_string(),
            });
        }
        let fence =
            self.validate_retry_checkpoint_against_durable_chain(run, &checkpoint, next_seq)?;
        let command = crate::shard::types::RecoverRunCommand::for_retry(checkpoint, next_seq)?
            .with_recovered_fencing_token(Some(fence));
        let shard = self.shard_for(run)?;
        shard.enqueue(ShardCommand::Recover {
            command: Box::new(command),
        })
    }
}
