use super::group::selected_flush_len;
use super::stage::{stage_queued_event, stage_queued_inputs};
use super::{
    DurabilityProfile, FjallJournal, JournalError, JournalWriterFlushReport, JournalWriterQueue,
    JournalWriterQueueState,
};

#[derive(Clone, Copy, PartialEq, Eq)]
enum FlushDurability {
    ProfileDriven,
    SyncAll,
}

struct PreparedBatch {
    batch: fjall::OwnedWriteBatch,
    has_strict: bool,
}

impl JournalWriterQueue {
    pub fn flush_batch(
        &self,
        journal: &FjallJournal,
    ) -> Result<JournalWriterFlushReport, JournalError> {
        self.flush_batch_with_durability(journal, FlushDurability::ProfileDriven)
    }

    pub fn flush_batch_durable(
        &self,
        journal: &FjallJournal,
    ) -> Result<JournalWriterFlushReport, JournalError> {
        self.flush_batch_with_durability(journal, FlushDurability::SyncAll)
    }

    fn flush_batch_with_durability(
        &self,
        journal: &FjallJournal,
        durability: FlushDurability,
    ) -> Result<JournalWriterFlushReport, JournalError> {
        let mut state = self
            .state
            .lock()
            .map_err(|_| JournalError::WriteLockPoisoned)?;
        let length = selected_flush_len(&state, self.batch_size)?;
        if length == 0 {
            return Ok(JournalWriterFlushReport {
                drained: 0,
                written: 0,
            });
        }
        let pending_bytes = pending_bytes_after_retirement(&state, length)?;
        // Queue state only serializes this queue. Protect the absence checks
        // through commit against other queues, public batches and direct writes.
        let _write_guard = journal
            .write_lock
            .lock()
            .map_err(|_| JournalError::WriteLockPoisoned)?;
        let prepared = prepare_batch(
            &state,
            journal,
            length,
            durability,
            self.max_event_payload_bytes,
        )?;
        #[cfg(test)]
        super::crash_dst::before_commit();
        commit_prepared(prepared, journal)?;
        #[cfg(test)]
        super::crash_dst::after_commit();
        Ok(retire_committed(&mut state, length, pending_bytes))
    }
}

fn prepare_batch(
    state: &JournalWriterQueueState,
    journal: &FjallJournal,
    length: usize,
    durability: FlushDurability,
    max_event_payload_bytes: u32,
) -> Result<PreparedBatch, JournalError> {
    let mut prepared = PreparedBatch {
        batch: journal.database.batch(),
        has_strict: durability == FlushDurability::SyncAll,
    };
    let mut staged_keys = std::collections::HashSet::new();
    let mut staged_inputs = std::collections::HashMap::new();
    for item in state.pending.iter().take(length) {
        prepared.has_strict |= item.profile == DurabilityProfile::Strict;
        if let Some(inputs) = item.retained_inputs.as_ref() {
            stage_queued_inputs(&mut prepared.batch, journal, inputs, &mut staged_inputs)?;
        }
        stage_queued_event(
            &mut prepared.batch,
            journal,
            &item.event,
            &mut staged_keys,
            max_event_payload_bytes,
        )?;
    }
    Ok(prepared)
}

fn commit_prepared(prepared: PreparedBatch, journal: &FjallJournal) -> Result<(), JournalError> {
    let PreparedBatch { batch, has_strict } = prepared;
    #[cfg(test)]
    inject_commit_failure(journal)?;
    match (has_strict, batch.is_empty()) {
        (true, true) => journal.persist_strict()?,
        (true, false) => journal.disk.commit_synced(batch)?,
        // Buffer drains Fjall's process-local WAL without promising a power-loss barrier.
        // An idempotent retry can stage no new rows. Fjall skips empty commits.
        (false, true) => journal.database.persist(fjall::PersistMode::Buffer)?,
        (false, false) => batch
            .durability(Some(fjall::PersistMode::Buffer))
            .commit()?,
    }
    Ok(())
}

fn retire_committed(
    state: &mut JournalWriterQueueState,
    written: usize,
    pending_bytes: u64,
) -> JournalWriterFlushReport {
    state.pending.drain(..written);
    state.pending_bytes = pending_bytes;
    JournalWriterFlushReport {
        drained: written,
        written,
    }
}

fn pending_bytes_after_retirement(
    state: &JournalWriterQueueState,
    written: usize,
) -> Result<u64, JournalError> {
    if state.pending.len() < written {
        return Err(JournalError::WriteLockPoisoned);
    }
    let retired_bytes = state
        .pending
        .iter()
        .take(written)
        .try_fold(0_u64, |total, item| {
            total
                .checked_add(item.record_bytes)
                .ok_or(JournalError::WriteLockPoisoned)
        })?;
    super::pending_room::retire(state.pending_bytes, retired_bytes)
        .ok_or(JournalError::WriteLockPoisoned)
}

#[cfg(test)]
fn inject_commit_failure(journal: &FjallJournal) -> Result<(), JournalError> {
    if journal.consume_batch_commit_failure_for_test() {
        return Err(JournalError::Fjall(fjall::Error::Io(
            std::io::Error::other("injected queue batch commit failure (test hook)"),
        )));
    }
    Ok(())
}
