impl Shard {
    /// Runs a command whose sender has already been told it was accepted.
    fn dispatch_ipc_delivery(&mut self, cmd: ShardCommand) -> RuntimeResult<bool> {
        match cmd {
            ShardCommand::IpcCancel { run } => {
                self.settle_delivery(run, |shard| shard.handle_cancel(run, None))?;
            }
            _ => return Err(Self::invalid_command_group()),
        }
        Ok(true)
    }

    fn settle_delivery(
        &mut self,
        run: RunId,
        apply: impl FnOnce(&mut Self) -> RuntimeResult<()>,
    ) -> RuntimeResult<()> {
        use crate::shard::delivery::{Settlement, settle};
        let before = self.journal_sequence_for(run).get();
        let result = apply(self);
        let after = self.journal_sequence_for(run).get();
        let refusal = result
            .as_ref()
            .is_err_and(RuntimeError::is_delivery_refusal);
        match settle(result.is_err(), refusal, before, after) {
            Settlement::Applied | Settlement::Refused => Ok(()),
            Settlement::Stop => result,
        }
    }
}

impl Shard {
    pub(crate) fn knows_run(&self, run: RunId) -> bool {
        self.run_state_contains(run)
            || self.terminal_runs_contains(run)
            || self.command_queue.pending_for(run) > 0
    }
}
