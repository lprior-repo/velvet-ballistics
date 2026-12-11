#![forbid(unsafe_code)]
use super::types::JournalWriteBatch;
use crate::error::JournalError;

impl<'j> JournalWriteBatch<'j> {
    /// Sets strict durability for the commit.
    pub fn strict(mut self) -> Self {
        self.strict = true;
        self.inner = self.inner.durability(Some(fjall::PersistMode::SyncAll));
        self
    }

    /// Commits the batch atomically.
    ///
    /// Returns `Err(JournalError::BatchAborted)` when a prior `put_*` /
    /// `append_event` staging step set `self.aborted = true`. The batch
    /// is **never** committed in this case — neither the staged records
    /// nor any partial state are made durable. Master §49
    /// Crash-Consistency Rule forbids silent success on a partial
    /// barrier; the typed error is the only honest return value.
    ///
    /// Does not acquire `journal.write_lock`: callers that require
    /// read-modify-write serialization (such as `commit_run_submission_validated`,
    /// `append_strict`, and `put_run_header`) hold `write_lock` across staging
    /// and commit.
    pub fn commit(self) -> Result<(), JournalError> {
        if self.aborted {
            return Err(JournalError::BatchAborted);
        }
        // Test-only fault injection: return a synthetic `JournalError::Fjall`
        // BEFORE the real `OwnedWriteBatch` reaches the storage engine. This
        // proves the `append_strict` commit-failure contract (vb-o6qcf.3): the
        // staged event is never made visible because the batch never commits,
        // and a retry re-stages and commits cleanly (idempotent Ok). The hook
        // is consumed exactly once, so a subsequent real commit succeeds.
        // cfg(test) guarantees this path is absent from non-test builds.
        #[cfg(test)]
        if self.journal.consume_batch_commit_failure_for_test() {
            return Err(JournalError::Fjall(fjall::Error::Io(std::io::Error::new(
                std::io::ErrorKind::Other,
                "injected batch commit failure (test hook)",
            ))));
        }
        // Fjall short-circuits an empty OwnedWriteBatch::commit() without
        // executing the WAL sync barrier. When strict durability was requested,
        // enforce the SyncAll barrier explicitly so earlier unsynced writes
        // are made durable before returning Ok(()).
        if self.strict && self.inner.is_empty() {
            self.journal.persist_strict()?;
        }
        self.inner.commit()?;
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
