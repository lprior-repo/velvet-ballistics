impl Shard {
    /// Runs a command whose sender has already been told it was accepted.
    fn dispatch_ipc_delivery(&mut self, cmd: ShardCommand) -> RuntimeResult<bool> {
        match cmd {
            ShardCommand::IpcCancel { run } => {
                let over = !self.run_state_contains(run) && self.terminal_runs_contains(run);
                self.settle_delivery(run, |shard| shard.handle_cancel(run, None))?;
                if over {
                    let reason = String::from("the run was already over");
                    self.trace_ring.record_dropped_command(run, reason);
                }
            }
            _ => return Err(Self::invalid_command_group()),
        }
        Ok(true)
    }

    /// Whether this shard holds, has finished or is about to receive the run.
    pub(crate) fn knows_run(&self, run: RunId) -> bool {
        self.run_state_contains(run)
            || self.terminal_runs_contains(run)
            || self.command_queue.pending_for(run) > 0
    }

    pub(super) fn settle_delivery(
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
        let ended = self.terminal_runs_contains(run);
        match settle(result.is_err(), refusal, before, after, ended) {
            Settlement::Applied | Settlement::RunEnded => Ok(()),
            Settlement::Refused => {
                if let Err(refusal) = result {
                    self.trace_ring
                        .record_dropped_command(run, refusal.to_string());
                }
                Ok(())
            }
            Settlement::Stop => result,
        }
    }
}

impl Shard {
    pub(crate) fn cancel_request(&self, run: RunId) -> crate::shard::CancelRequest {
        crate::shard::delivery::cancel_request(
            self.run_state_contains(run),
            self.command_queue.holds_submission_of(run),
            self.terminal_runs_contains(run),
        )
    }
}
