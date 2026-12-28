const CALLS: [&str; 3] = ["stage_limit::within", "stage_limit::accumulate", "stage_limit::visible"];
#[path = "crates/vb_storage/src/batch/artifact_acceptance.rs"]
mod artifact_acceptance {
impl JournalWriteBatch<'_> {
    fn stage_artifact_sequence(&mut self, next: u64) -> Result<(), JournalError> {
        let key = crate::journal::artifact_acceptance::LAST_ISSUED_KEY;
        let value = next.to_be_bytes();
        let bytes = u64::try_from(key.len().saturating_add(value.len()))
            .map_err(|_| JournalError::SequenceOverflow)?;
        let attempted = crate::stage_limit::accumulate(self.staged_bytes, bytes)
            .ok_or(JournalError::SequenceOverflow)?;
        if let Some(limit) = self.byte_limit
            && !crate::stage_limit::within(attempted, limit)
        {
            return Err(JournalError::JournalBatchBytesExceeded { attempted, limit });
        }
        self.inner
            .insert(&self.journal.artifact_acceptance, key, value);
        self.staged_bytes = attempted;
        Ok(())
    }
}
}
#[path = "crates/vb_storage/src/batch/types.rs"]
mod types {
impl<'j> JournalWriteBatch<'j> {
    #[must_use]
    pub fn len(&self) -> usize {
        crate::stage_limit::visible(self.aborted, self.inner.len())
    }
}
}
