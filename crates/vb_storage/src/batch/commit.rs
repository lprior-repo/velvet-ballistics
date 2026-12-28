#![forbid(unsafe_code)]
use super::types::JournalWriteBatch;
use crate::error::JournalError;

impl<'j> JournalWriteBatch<'j> {
    pub fn strict(mut self) -> Self {
        self.strict = true;
        self
    }

    /// A staged event does not reserve its key. Reject the entire batch if
    /// another writer committed any of its events since staging.
    pub fn commit(self) -> Result<(), JournalError> {
        if self.aborted {
            return Err(JournalError::BatchAborted);
        }
        let guard = self
            .journal
            .write_lock
            .lock()
            .map_err(|_| JournalError::WriteLockPoisoned)?;
        // Run/sequence order makes the reported conflict reproducible.
        for &(run, seq) in &self.staged_event_keys {
            if self
                .journal
                .events
                .contains_key(crate::keys::run_event_key(run, seq)?)?
            {
                return Err(JournalError::DuplicateEvent { run, seq });
            }
            self.journal.check_append_baseline(run, seq)?;
        }
        self.commit_locked(&guard)
    }

    // Internal writers that already held this journal's lock while checking
    // and staging each row can commit without re-entering the mutex.
    pub(crate) fn commit_locked(
        self,
        _guard: &std::sync::MutexGuard<'_, ()>,
    ) -> Result<(), JournalError> {
        if self.aborted {
            return Err(JournalError::BatchAborted);
        }
        self.check_places()?;
        #[cfg(test)]
        if self.journal.consume_batch_commit_failure_for_test() {
            return Err(JournalError::Fjall(fjall::Error::Io(
                std::io::Error::other("injected batch commit failure (test hook)"),
            )));
        }
        match (self.strict, self.inner.is_empty()) {
            (true, true) => self.journal.persist_strict()?,
            (true, false) => self.journal.disk.commit_synced(self.inner)?,
            (false, _) => self.inner.commit()?,
        }
        Ok(())
    }

    // The whole batch counts, so rows may be staged in any order.
    fn check_places(&self) -> Result<(), JournalError> {
        for &(run, seq) in &self.staged_event_keys {
            let staged = seq.get().checked_sub(1).is_some_and(|previous| {
                let row = (run, crate::types::EventSeq::new(previous));
                self.staged_event_keys.contains(&row) || self.staged_snapshots.contains(&row)
            });
            self.journal.check_append_place(run, seq, staged)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod strict_empty_commit_tests {
    use super::JournalWriteBatch;
    use crate::{error::JournalError, journal::FjallJournal};

    #[test]
    fn empty_strict_batch_enforces_persist_strict_barrier() -> Result<(), String> {
        let dir = tempfile::tempdir().map_err(|e| format!("tempdir failed: {e}"))?;
        let journal =
            FjallJournal::open(dir.path(), None).map_err(|e| format!("open failed: {e}"))?;

        journal.fail_next_persist_for_test();
        let failed = JournalWriteBatch::new(&journal).strict().commit();
        if !matches!(failed, Err(JournalError::StrictDurabilityFailed)) {
            return Err(format!(
                "empty strict batch must enforce persist_strict, got {failed:?}"
            ));
        }

        JournalWriteBatch::new(&journal)
            .strict()
            .commit()
            .map_err(|e| format!("retry empty strict batch commit failed: {e}"))?;
        Ok(())
    }

    #[test]
    fn empty_non_strict_batch_does_not_invoke_persist_strict() -> Result<(), String> {
        let dir = tempfile::tempdir().map_err(|e| format!("tempdir failed: {e}"))?;
        let journal =
            FjallJournal::open(dir.path(), None).map_err(|e| format!("open failed: {e}"))?;

        journal.fail_next_persist_for_test();
        JournalWriteBatch::new(&journal)
            .commit()
            .map_err(|e| format!("empty non-strict commit failed: {e}"))?;
        if !journal.consume_persist_failure_for_test() {
            return Err(String::from(
                "non-strict empty batch unexpectedly consumed persist_strict hook",
            ));
        }
        Ok(())
    }
}
