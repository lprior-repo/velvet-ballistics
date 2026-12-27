const CALLS: [&str; 3] = ["fencing_kernel::next_fence", "fencing_kernel::restored_counter", "fencing_kernel::may_act"];

#[path = "crates/vb_runtime/src/shard/fencing.rs"]
mod fencing {
impl FencingTokens {
    pub(crate) fn prepare_mint(&mut self, run: RunId) -> crate::RuntimeResult<FencingToken> {
        let token = super::fencing_kernel::next_fence(self.next).ok_or(
            crate::RuntimeError::UnsupportedOperation {
                operation: "action_fencing_exhausted",
            },
        )?;
        if !self.current.contains_key(&run) {
            self.current
                .try_reserve(1)
                .map_err(|_| crate::RuntimeError::from(vb_storage::JournalError::QueueFull))?;
        }
        Ok(token)
    }

    pub(crate) fn restore(&mut self, run: RunId, token: FencingToken) {
        if token == 0 {
            return;
        }
        self.next = super::fencing_kernel::restored_counter(self.next, token);
        self.current.insert(run, token);
    }

    pub(crate) fn accepts(&self, run: RunId, token: FencingToken) -> bool {
        super::fencing_kernel::may_act(self.current.get(&run).copied(), token)
    }

}
}

#[path = "crates/vb_runtime/src/shard/lifecycle/chunk_004.rs"]
mod chunk_004 {
impl Shard {
    fn require_current_fencing_token(&self, ticket: ActionTicket) -> RuntimeResult<()> {
        if self
            .fencing_tokens
            .accepts(ticket.run, ticket.fencing_token)
        {
            Ok(())
        } else {
            Err(RuntimeError::StaleFencingToken {
                incoming: ticket.fencing_token,
            })
        }
    }

}
}
