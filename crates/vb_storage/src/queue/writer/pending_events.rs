use super::{JournalError, JournalEvent, JournalWriterQueue};

impl JournalWriterQueue {
    /// The rows that wait, oldest first.
    pub fn pending_events(&self) -> Result<Vec<JournalEvent>, JournalError> {
        let state = self
            .state
            .lock()
            .map_err(|_| JournalError::WriteLockPoisoned)?;
        Ok(state
            .pending
            .iter()
            .map(|item| item.event.clone())
            .collect())
    }
}
