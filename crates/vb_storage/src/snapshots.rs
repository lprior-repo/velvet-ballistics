#![forbid(unsafe_code)]

use crate::{
    codec::{decode_record, encode_record},
    constants::{MAGIC_SNAPSHOT, MAX_SNAPSHOT_BYTES},
    error::JournalError,
    keys::run_snapshot_key,
    recovery::RunSnapshot,
    trimming::{TrimError, TrimResult, helpers::snapshot_prefix_key},
    types::{EventSeq, RecordEnvelope, StorageKey},
};

use crate::journal::FjallJournal;
use fjall::Readable;
use vb_core::RunId;

impl FjallJournal {
    pub fn put_snapshot(&self, snapshot: &RunSnapshot) -> Result<(), JournalError> {
        let key = run_snapshot_key(snapshot.run, snapshot.seq)?;
        let value = encode_record(
            MAGIC_SNAPSHOT,
            crate::records::RecordKind::Snapshot,
            snapshot.seq.get(),
            snapshot,
            MAX_SNAPSHOT_BYTES,
        )?;
        // Serialize publication with append checks that infer a legacy baseline.
        let _write_guard = self
            .write_lock
            .lock()
            .map_err(|_| JournalError::WriteLockPoisoned)?;
        let mut batch = self.database.batch();
        batch.insert(&self.run_snapshot, key.to_vec(), value);
        let batch = batch.durability(Some(fjall::PersistMode::SyncAll));
        batch.commit()?;
        Ok(())
    }

    pub(crate) fn latest_snapshot_row(
        &self,
        view: &fjall::Snapshot,
        run: RunId,
    ) -> Option<fjall::Guard> {
        view.prefix(&self.run_snapshot, snapshot_prefix_key(run))
            .next_back()
    }

    pub(crate) fn latest_snapshot_in(
        &self,
        view: &fjall::Snapshot,
        run: RunId,
    ) -> TrimResult<Option<RunSnapshot>> {
        let Some(row) = self.latest_snapshot_row(view, run) else {
            return Ok(None);
        };
        let (key, value) = row.into_inner()?;
        let seq = decode_snapshot_seq(key.as_ref(), run)?;
        let (envelope, snapshot) =
            decode_record(value.as_ref(), MAGIC_SNAPSHOT, MAX_SNAPSHOT_BYTES)?;
        validate_snapshot_read(&envelope, run, seq, &snapshot)?;
        Ok(Some(snapshot))
    }

    pub fn snapshot(
        &self,
        run: vb_core::RunId,
        seq: EventSeq,
    ) -> Result<Option<RunSnapshot>, JournalError> {
        let key = run_snapshot_key(run, seq)?;
        self.decode_optional_with(
            &self.run_snapshot,
            key.as_slice(),
            MAGIC_SNAPSHOT,
            MAX_SNAPSHOT_BYTES,
            |envelope, snapshot| validate_snapshot_read(envelope, run, seq, snapshot),
        )
    }
}

pub(crate) fn decode_snapshot_seq(key: &[u8], run: RunId) -> TrimResult<EventSeq> {
    match crate::keys::decode_storage_key(key) {
        Ok(StorageKey::RunSnapshot { run: key_run, seq })
            if crate::keys::trim_scope::owns_key(key_run.get(), run.get()) =>
        {
            Ok(seq)
        }
        _ => Err(TrimError::IncompleteTrim { deleted_count: 0 }),
    }
}

fn validate_snapshot_read(
    envelope: &RecordEnvelope,
    run: vb_core::RunId,
    seq: EventSeq,
    snapshot: &RunSnapshot,
) -> Result<(), JournalError> {
    use crate::codec::sequence::{self, RowOrder};
    match sequence::judge(snapshot.run == run, seq.get(), snapshot.seq.get()) {
        RowOrder::WrongRun => Err(JournalError::WrongRun {
            expected: run,
            actual: snapshot.run,
        }),
        RowOrder::Gap => Err(JournalError::SequenceGap {
            expected: seq,
            actual: snapshot.seq,
        }),
        RowOrder::InOrder
            if !sequence::one_number(seq.get(), envelope.sequence, snapshot.seq.get()) =>
        {
            Err(JournalError::ReplayEnvelopeSequenceMismatch {
                run,
                envelope_seq: envelope.sequence,
                payload_seq: seq.get(),
            })
        }
        RowOrder::InOrder => Ok(()),
    }
}
