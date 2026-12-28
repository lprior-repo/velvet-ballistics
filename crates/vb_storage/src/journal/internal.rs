#[cfg(test)]
use crate::codec::decode_journal_event;
use crate::{
    codec::{EnforceKindParity, decode_record, encode_record},
    constants::{MAGIC_JOURNAL_EVENT, MAX_JOURNAL_EVENT_PAYLOAD_BYTES},
    error::JournalError,
    events::JournalEvent,
    journal::FjallJournal,
    keys::run_event_key,
    types::RecordEnvelope,
};
use serde::de::DeserializeOwned;

impl FjallJournal {
    #[allow(clippy::unused_self)]
    pub(crate) fn decode_optional_with<T, F>(
        &self,
        keyspace: &fjall::Keyspace,
        key: &[u8],
        magic: u32,
        max_bytes: u32,
        validate: F,
    ) -> Result<Option<T>, JournalError>
    where
        T: DeserializeOwned + EnforceKindParity,
        F: FnOnce(&RecordEnvelope, &T) -> Result<(), JournalError>,
    {
        let Some(value) = keyspace.get(key)? else {
            return Ok(None);
        };
        let (envelope, record) = decode_record(value.as_ref(), magic, max_bytes)?;
        validate(&envelope, &record)?;
        Ok(Some(record))
    }

    pub(crate) fn append_unfsynced(&self, event: &JournalEvent) -> Result<(), JournalError> {
        let _guard = self
            .write_lock
            .lock()
            .map_err(|_| JournalError::WriteLockPoisoned)?;
        let key = run_event_key(event.run_id(), event.seq())?;
        if !event.is_valid() {
            return Err(JournalError::InvalidEvent);
        }
        if self.events.contains_key(key)? {
            return Err(JournalError::DuplicateEvent {
                run: event.run_id(),
                seq: event.seq(),
            });
        }
        self.check_append_baseline(event.run_id(), event.seq())?;
        self.check_append_place(event.run_id(), event.seq(), false)?;
        let value = encode_record(
            MAGIC_JOURNAL_EVENT,
            event.record_kind(),
            event.seq().get(),
            event,
            MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
        )?;
        let mut batch = self.database.batch();
        self.stage_recovery_index_ops(&mut batch, event)?;
        batch.insert(&self.events, key, value);
        batch.commit()?;
        Ok(())
    }

    /// Writes a row as an old or damaged database may hold it, without any check of its place.
    #[cfg(any(test, feature = "test-util"))]
    pub fn insert_event_unchecked(&self, event: &JournalEvent) -> Result<(), JournalError> {
        let value = encode_record(
            MAGIC_JOURNAL_EVENT,
            event.record_kind(),
            event.seq().get(),
            event,
            MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
        )?;
        let mut batch = self.database.batch();
        self.stage_recovery_index_ops(&mut batch, event)?;
        batch.insert(
            &self.events,
            run_event_key(event.run_id(), event.seq())?,
            value,
        );
        batch.commit()?;
        Ok(())
    }

    #[cfg(test)]
    pub(crate) fn append_queued_unfsynced(&self, event: &JournalEvent) -> Result<(), JournalError> {
        match self.append_unfsynced(event) {
            Ok(()) => Ok(()),
            Err(JournalError::DuplicateEvent { run, seq }) => {
                let key = run_event_key(run, seq)?;
                let Some(value) = self.events.get(key)? else {
                    return Err(JournalError::DuplicateEvent { run, seq });
                };
                let (_, existing) = decode_journal_event(
                    value.as_ref(),
                    MAGIC_JOURNAL_EVENT,
                    MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
                )?;
                if existing == *event {
                    Ok(())
                } else {
                    Err(JournalError::DuplicateEvent { run, seq })
                }
            }
            Err(e) => Err(e),
        }
    }
}

#[test]
fn optional_record_validation_order() -> Result<(), Box<dyn std::error::Error>> {
    use crate::constants::{MAGIC_BLOB, MAGIC_WORKFLOW_SOURCE};
    use crate::records::{RecordKind, WorkflowSourceRecord};
    let dir = tempfile::tempdir()?;
    let journal = FjallJournal::open(dir.path(), None)?;
    for size in [0, 1, 127, 128, 255] {
        let source = vec![1u8; size];
        let digest = vb_core::WorkflowDigest::from_bytes(blake3::hash(&source).into());
        let row = WorkflowSourceRecord { digest, source };
        let key = crate::keys::workflow_source_key(digest.as_bytes())?;
        let payload = postcard::to_allocvec(&row)?;
        let limit = u32::try_from(payload.len())?;
        let calls = std::cell::Cell::new(0);
        let read = |magic, max, accept| {
            journal.decode_optional_with(
                &journal.workflow_source,
                &key,
                magic,
                max,
                |_, _: &WorkflowSourceRecord| {
                    calls.set(calls.get() + 1);
                    if accept {
                        Ok(())
                    } else {
                        Err(JournalError::InvalidEvent)
                    }
                },
            )
        };
        if read(MAGIC_WORKFLOW_SOURCE, limit, true)?.is_some() {
            return Err("unexpected row".into());
        }
        let bytes = encode_record(
            MAGIC_WORKFLOW_SOURCE,
            RecordKind::WorkflowSource,
            0,
            &row,
            limit,
        )?;
        journal.workflow_source.insert(key.to_vec(), bytes)?;
        if read(MAGIC_BLOB, limit, true).is_ok()
            || read(MAGIC_WORKFLOW_SOURCE, limit - 1, true).is_ok()
            || calls.get() != 0
            || !matches!(
                read(MAGIC_WORKFLOW_SOURCE, limit, false),
                Err(JournalError::InvalidEvent)
            )
            || read(MAGIC_WORKFLOW_SOURCE, limit, true)? != Some(row)
            || calls.get() != 2
        {
            return Err("optional decode or validation order".into());
        }
    }
    Ok(())
}
