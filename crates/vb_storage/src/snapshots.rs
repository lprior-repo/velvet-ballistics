#![forbid(unsafe_code)]

use crate::{
    codec::encode_record,
    constants::{MAGIC_SNAPSHOT, MAX_SNAPSHOT_BYTES},
    error::JournalError,
    keys::run_snapshot_key,
    recovery::RunSnapshot,
    types::{EventSeq, RecordEnvelope},
};

use crate::journal::FjallJournal;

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
        let mut batch = self.database.batch();
        batch.insert(&self.run_snapshot, key.to_vec(), value);
        let batch = batch.durability(Some(fjall::PersistMode::SyncAll));
        batch.commit()?;
        Ok(())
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

fn validate_snapshot_read(
    envelope: &RecordEnvelope,
    run: vb_core::RunId,
    seq: EventSeq,
    snapshot: &RunSnapshot,
) -> Result<(), JournalError> {
    if snapshot.run != run {
        return Err(JournalError::WrongRun {
            expected: run,
            actual: snapshot.run,
        });
    }
    if snapshot.seq != seq {
        return Err(JournalError::SequenceGap {
            expected: seq,
            actual: snapshot.seq,
        });
    }
    if envelope.sequence != seq.get() {
        return Err(JournalError::ReplayEnvelopeSequenceMismatch {
            run,
            envelope_seq: envelope.sequence,
            payload_seq: seq.get(),
        });
    }
    Ok(())
}
