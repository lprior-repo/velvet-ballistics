#![forbid(unsafe_code)]

use crate::{
    constants::{MAX_CHECKPOINT_BYTES, PREFIX_RUN_CHECKPOINT},
    error::JournalError,
    journal::FjallJournal,
    keys::run_checkpoint_key,
    types::{EventSeq, StorageKey},
};
use vb_core::RunId;

/// The prefix byte and the run number: every checkpoint row of one run begins with them.
const RUN_PREFIX_BYTES: usize = 9;
/// A new image leaves the two newest checkpoints of its run.
const KEEP_NEWEST: usize = 2;

impl FjallJournal {
    pub fn put_checkpoint(
        &self,
        run: RunId,
        seq: EventSeq,
        bytes: &[u8],
    ) -> Result<(), JournalError> {
        let key = run_checkpoint_key(run, seq)?;
        check_len(bytes)?;
        let _guard = self
            .write_lock
            .lock()
            .map_err(|_| JournalError::WriteLockPoisoned)?;
        let mut batch = self.database.batch();
        batch.insert(&self.run_checkpoint, key.to_vec(), bytes);
        for stale in self.stale_checkpoints(run, seq)? {
            batch.remove(&self.run_checkpoint, stale);
        }
        self.disk.commit_synced(batch)?;
        Ok(())
    }

    /// The stored images of a run, oldest first.
    pub fn checkpoints(&self, run: RunId) -> Result<Vec<(EventSeq, Vec<u8>)>, JournalError> {
        self.run_checkpoint
            .prefix(run_prefix(run)?)
            .map(|row| {
                let (key, value) = row.into_inner()?;
                Ok((checkpoint_seq(key.as_ref())?, value.to_vec()))
            })
            .collect()
    }

    /// The key of the newest image of a run that this database can read back.
    pub(crate) fn newest_checkpoint(
        &self,
        run: RunId,
    ) -> Result<Option<(EventSeq, Vec<u8>)>, JournalError> {
        let Some(row) = self.run_checkpoint.prefix(run_prefix(run)?).next_back() else {
            return Ok(None);
        };
        let (key, value) = row.into_inner()?;
        Ok(Some((checkpoint_seq(key.as_ref())?, value.to_vec())))
    }

    pub(crate) fn delete_checkpoints_in_batch(
        &self,
        batch: &mut fjall::OwnedWriteBatch,
        run: RunId,
    ) -> Result<(), JournalError> {
        for row in self.run_checkpoint.prefix(run_prefix(run)?) {
            let (key, _) = row.into_inner()?;
            batch.remove(&self.run_checkpoint, key);
        }
        Ok(())
    }

    /// Keys the image at `seq` leaves behind: everything but the newest two.
    fn stale_checkpoints(&self, run: RunId, seq: EventSeq) -> Result<Vec<Vec<u8>>, JournalError> {
        let mut rows = self
            .run_checkpoint
            .prefix(run_prefix(run)?)
            .map(|row| {
                let (key, _) = row.into_inner()?;
                Ok((checkpoint_seq(key.as_ref())?, key.to_vec()))
            })
            .collect::<Result<Vec<_>, JournalError>>()?;
        rows.push((seq, run_checkpoint_key(run, seq)?.to_vec()));
        rows.sort_by(|left, right| right.0.cmp(&left.0));
        Ok(rows
            .into_iter()
            .skip(KEEP_NEWEST)
            .map(|(_, key)| key)
            .collect())
    }
}

fn run_prefix(run: RunId) -> Result<[u8; RUN_PREFIX_BYTES], JournalError> {
    let key = run_checkpoint_key(run, EventSeq::ZERO)?;
    let mut prefix = [0u8; RUN_PREFIX_BYTES];
    prefix.copy_from_slice(&key[..RUN_PREFIX_BYTES]);
    Ok(prefix)
}

fn checkpoint_seq(key: &[u8]) -> Result<EventSeq, JournalError> {
    match crate::keys::decode_storage_key(key) {
        Ok(StorageKey::RunCheckpoint { seq, .. }) => Ok(seq),
        _ => Err(malformed(key)),
    }
}

fn malformed(key: &[u8]) -> JournalError {
    JournalError::MalformedKeyspaceRow {
        prefix: key.first().copied().unwrap_or(PREFIX_RUN_CHECKPOINT),
        expected_len: RUN_PREFIX_BYTES.saturating_add(8),
        actual_len: key.len(),
    }
}

fn check_len(bytes: &[u8]) -> Result<(), JournalError> {
    let len = u32::try_from(bytes.len()).map_err(|_| JournalError::PayloadTooLarge {
        len: u32::MAX,
        max: MAX_CHECKPOINT_BYTES,
    })?;
    if len > MAX_CHECKPOINT_BYTES {
        return Err(JournalError::PayloadTooLarge {
            len,
            max: MAX_CHECKPOINT_BYTES,
        });
    }
    Ok(())
}
