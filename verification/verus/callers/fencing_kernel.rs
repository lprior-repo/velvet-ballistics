const CALLS: [&str; 2] = ["fencing_kernel::next_fence", "fencing_kernel::restored_counter"];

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

}
}
