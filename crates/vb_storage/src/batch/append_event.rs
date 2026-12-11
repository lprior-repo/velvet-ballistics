#![forbid(unsafe_code)]
use super::types::JournalWriteBatch;
use crate::codec::encode_record;
use crate::constants::{MAGIC_JOURNAL_EVENT, MAX_BATCH_COUNT, MAX_JOURNAL_EVENT_PAYLOAD_BYTES};
use crate::error::JournalError;
use crate::events::JournalEvent;
use crate::keys::run_event_key;

impl<'j> JournalWriteBatch<'j> {
    /// Appends a journal event into the batch.
    ///
    /// # Invariant I20
    /// Duplicate event detection is enforced at `append_event` time by
    /// checking both the current batch's staged keys and the journal's
    /// keyspace for already-committed events. Same-batch duplicate
    /// keys are rejected before Fjall can collapse them silently.
    ///
    /// # Guard Precedence (C6)
    /// 1. Key construction
    /// 2. Semantic event validation
    /// 3. Same-batch duplicate check (HashSet guard)
    /// 4. Durable duplicate check → aborts batch
    /// 5. Count capacity check (QueueFull)
    /// 6. Per-record encoding / payload size check (PayloadTooLarge)
    /// 7. Accumulated byte admission check (JournalBatchBytesExceeded)
    /// 8. Insert into inner OwnedWriteBatch
    ///
    /// # Preconditions (requires)
    /// - The batch is not already aborted.
    /// - `event.run_id()` and `event.seq()` form a valid key.
    /// - `event` payload is bounded by `MAX_JOURNAL_EVENT_PAYLOAD_BYTES`.
    ///
    /// # Postconditions (ensures)
    /// - On success: the event is staged in `inner`, `staged_bytes` is
    ///   incremented by the full encoded record length.
    /// - On `DuplicateStagedKey`: no state mutated, batch remains open.
    /// - On `DuplicateEvent`: batch is aborted, no state mutated.
    /// - On `QueueFull`: no state mutated, batch remains open.
    /// - On `PayloadTooLarge`: no state mutated.
    /// - On `JournalBatchBytesExceeded`: no state mutated,
    ///   `staged_bytes` unchanged, batch remains open.
    pub fn append_event(&mut self, event: &JournalEvent) -> Result<(), JournalError> {
        let key = run_event_key(event.run_id(), event.seq())?;
        if !event.is_valid() {
            return Err(JournalError::InvalidEvent);
        }
        // Same-batch duplicate guard (vb-1rqz7.18 / vb-byk3q / SA-003).
        //
        // `journal.events.contains_key` only inspects the durable
        // memtable; it cannot see entries staged into the current
        // `OwnedWriteBatch` but not yet committed. Without this
        // HashSet-based guard, two `append_event` calls with the same
        // `(run, seq)` would both pass the durable check and Fjall
        // would silently overwrite the first value at commit time.
        if self.staged_event_keys.contains(&key) {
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

        // Byte admission check: guard 6 per C6 contract.
        //
        // Uses checked_add to avoid overflow; overflow is rejected
        // with the same JournalBatchBytesExceeded error as a budget
        // overrun.  The encoded_len conversion is try_from on
        // principle, though the bounded payload guarantees it always
        // fits in u64 on all practical targets.
        let encoded_len = u64::try_from(value.len()).map_err(|_| JournalError::SequenceOverflow)?;
        let next_staged_bytes = match self.byte_limit {
            Some(limit) => {
                let attempted = match self.staged_bytes.checked_add(encoded_len) {
                    Some(total) => total,
                    None => {
                        return Err(JournalError::JournalBatchBytesExceeded {
                            attempted: u64::MAX,
                            limit,
                        });
                    }
                };
                if attempted > limit {
                    return Err(JournalError::JournalBatchBytesExceeded { attempted, limit });
                }
                attempted
            }
            None => self
                .staged_bytes
                .checked_add(encoded_len)
                .ok_or(JournalError::SequenceOverflow)?,
        };

        self.journal
            .stage_recovery_index_ops(&mut self.inner, event)?;
        self.inner.insert(&self.journal.events, key, value);
        self.staged_bytes = next_staged_bytes;
        // Record the key as staged so a subsequent append_event with
        // the same `(run, seq)` is rejected by the same-batch
        // duplicate guard above before the durable lookup.
        self.staged_event_keys.insert(key);
        Ok(())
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
        if batch.staged_event_bytes() != 0 || batch.len() != 0 || batch.is_aborted() {
            return Err(format!(
                "unexpected state after rejection: bytes={}, len={}, aborted={}",
                batch.staged_event_bytes(),
                batch.len(),
                batch.is_aborted()
            ));
        }
        Ok(())
    }
}
