const CALLS: [&str; 1] = ["stage_guard::grow"];

#[path = "crates/vb_storage/src/batch/append_event.rs"]
mod append_event {
impl<'j> JournalWriteBatch<'j> {
    pub fn append_event(&mut self, event: &JournalEvent) -> Result<(), JournalError> {
        let key = run_event_key(event.run_id(), event.seq())?;
        if !event.is_valid() {
            return Err(JournalError::InvalidEvent);
        }
        let identity = (event.run_id(), event.seq());
        if self.staged_event_keys.contains(&identity) {
            return Err(JournalError::DuplicateStagedKey {
                run: event.run_id(),
                seq: event.seq(),
            });
        }
        if self.journal.events.contains_key(key)? {
            self.aborted = true;
            return Err(JournalError::DuplicateEvent {
                run: event.run_id(),
                seq: event.seq(),
            });
        }
        self.journal
            .check_append_baseline(event.run_id(), event.seq())?;
        if self.inner.len() >= MAX_BATCH_COUNT {
            return Err(JournalError::QueueFull);
        }
        let value = encode_record(
            MAGIC_JOURNAL_EVENT,
            event.record_kind(),
            event.seq().get(),
            event,
            MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
        )?;

        let encoded_len = u64::try_from(value.len()).map_err(|_| JournalError::SequenceOverflow)?;
        let next_staged_bytes = self.staged_bytes_with(encoded_len)?;
        if event.is_terminal() {
            self.delete_checkpoints(event.run_id())?;
        }

        self.journal
            .stage_recovery_index_ops(&mut self.inner, event)?;
        self.inner.insert(&self.journal.events, key, value);
        self.staged_bytes = next_staged_bytes;
        self.staged_event_keys.insert(identity);
        Ok(())
    }

    fn staged_bytes_with(&self, encoded_len: u64) -> Result<u64, JournalError> {
        match (
            stage_guard::grow(self.staged_bytes, encoded_len, self.byte_limit),
            self.byte_limit,
        ) {
            (Growth::Fits(total), _) => Ok(total),
            (Growth::OverLimit(attempted), Some(limit)) => {
                Err(JournalError::JournalBatchBytesExceeded { attempted, limit })
            }
            (Growth::OverLimit(_), None) | (Growth::Overflow, _) => {
                Err(JournalError::SequenceOverflow)
            }
        }
    }

}
}
