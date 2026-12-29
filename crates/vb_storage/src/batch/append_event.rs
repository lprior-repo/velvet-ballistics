#![forbid(unsafe_code)]
use super::stage_guard::{self, Growth};
use super::types::JournalWriteBatch;
use crate::codec::encode_record;
use crate::constants::{MAGIC_JOURNAL_EVENT, MAX_BATCH_COUNT, MAX_JOURNAL_EVENT_PAYLOAD_BYTES};
use crate::error::JournalError;
use crate::events::JournalEvent;
use crate::keys::run_event_key;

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

#[cfg(test)]
mod append_event_accounting_tests {
    use super::JournalWriteBatch;
    use crate::{
        constants::DIGEST_BYTES, error::JournalError, events::JournalEvent, journal::FjallJournal,
        types::EventSeq,
    };
    use vb_core::{RunId, WorkflowDigest};

    fn make_accepted(run: RunId, seq: u64) -> JournalEvent {
        JournalEvent::RunAccepted {
            run,
            seq: EventSeq::new(seq),
            workflow: WorkflowDigest::from_bytes([0x22; DIGEST_BYTES]),
        }
    }

    #[test]
    fn append_event_tracks_staged_bytes_when_byte_limit_is_none() -> Result<(), String> {
        let dir = tempfile::tempdir().map_err(|e| format!("tempdir failed: {e}"))?;
        let journal =
            FjallJournal::open(dir.path(), None).map_err(|e| format!("open failed: {e}"))?;
        let run = RunId::new(81);

        let mut batch = JournalWriteBatch::new(&journal);
        batch.byte_limit = None;
        batch
            .append_event(&make_accepted(run, 0))
            .map_err(|e| format!("append_event failed: {e}"))?;
        if batch.staged_event_bytes() == 0 {
            return Err(String::from(
                "staged_event_bytes must track encoded event length even when byte_limit is None",
            ));
        }
        batch.commit().map_err(|e| format!("commit failed: {e}"))?;
        let events = journal
            .events_for_run(run)
            .map_err(|e| format!("events_for_run failed: {e}"))?;
        if events.len() != 1 {
            return Err(format!("expected 1 event, got {}", events.len()));
        }
        Ok(())
    }

    #[test]
    fn append_event_byte_limit_exceeded_leaves_staged_bytes_unchanged() -> Result<(), String> {
        let dir = tempfile::tempdir().map_err(|e| format!("tempdir failed: {e}"))?;
        let journal =
            FjallJournal::open(dir.path(), None).map_err(|e| format!("open failed: {e}"))?;
        let run = RunId::new(82);

        let mut batch = JournalWriteBatch::new(&journal);
        batch.byte_limit = Some(1);
        let outcome = batch.append_event(&make_accepted(run, 0));
        if !matches!(
            outcome,
            Err(JournalError::JournalBatchBytesExceeded { limit: 1, .. })
        ) {
            return Err(format!(
                "expected JournalBatchBytesExceeded(limit=1), got {outcome:?}"
            ));
        }
        if (batch.staged_event_bytes(), batch.len(), batch.is_aborted()) != (0, 0, false) {
            return Err(format!(
                "unexpected state after rejection: bytes={}, len={}, aborted={}",
                batch.staged_event_bytes(),
                batch.len(),
                batch.is_aborted()
            ));
        }
        Ok(())
    }

    #[test]
    fn appending_terminal_event_deletes_checkpoints_in_same_batch() -> Result<(), String> {
        let dir = tempfile::tempdir().map_err(|e| format!("tempdir failed: {e}"))?;
        let journal =
            FjallJournal::open(dir.path(), None).map_err(|e| format!("open failed: {e}"))?;
        let run = RunId::new(83);
        let other = RunId::new(84);
        journal
            .put_checkpoint(run, EventSeq::new(1), b"run")
            .map_err(|e| format!("put run checkpoint failed: {e}"))?;
        journal
            .put_checkpoint(other, EventSeq::new(1), b"other")
            .map_err(|e| format!("put other checkpoint failed: {e}"))?;
        let event = JournalEvent::RunKilled {
            run,
            seq: EventSeq::new(0),
            attempt: 1,
        };
        let mut batch = JournalWriteBatch::new(&journal);
        batch
            .append_event(&event)
            .map_err(|e| format!("append terminal event failed: {e}"))?;
        batch.commit().map_err(|e| format!("commit failed: {e}"))?;
        if !journal
            .checkpoints(run)
            .map_err(|e| format!("read run checkpoints failed: {e}"))?
            .is_empty()
        {
            return Err(String::from(
                "terminal append left checkpoints for the finished run",
            ));
        }
        if journal
            .checkpoints(other)
            .map_err(|e| format!("read other checkpoints failed: {e}"))?
            != vec![(EventSeq::new(1), b"other".to_vec())]
        {
            return Err(String::from(
                "terminal append changed another run's checkpoints",
            ));
        }
        if journal
            .events_for_run(run)
            .map_err(|e| format!("read events failed: {e}"))?
            .len()
            != 1
        {
            return Err(String::from(
                "terminal event was not committed with checkpoint deletion",
            ));
        }
        Ok(())
    }
}
