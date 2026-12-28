#![forbid(unsafe_code)]
use crate::batch::types::JournalWriteBatch;
use crate::codec::encode_record;
use crate::constants::{MAGIC_SNAPSHOT, MAX_SNAPSHOT_BYTES};
use crate::error::JournalError;
use crate::keys::run_snapshot_key;
use crate::records::RecordKind;
use crate::recovery::RunSnapshot;

impl<'j> JournalWriteBatch<'j> {
    #[cfg(test)]
    pub fn put_snapshot(&mut self, snapshot: &RunSnapshot) -> Result<(), JournalError> {
        let key = match run_snapshot_key(snapshot.run, snapshot.seq) {
            Ok(k) => k,
            Err(e) => {
                self.aborted = true;
                return Err(e);
            }
        };
        let value = match encode_record(
            MAGIC_SNAPSHOT,
            RecordKind::Snapshot,
            snapshot.seq.get(),
            snapshot,
            MAX_SNAPSHOT_BYTES,
        ) {
            Ok(v) => v,
            Err(e) => {
                self.aborted = true;
                return Err(e);
            }
        };
        self.inner.insert(&self.journal.run_snapshot, key, value);
        self.staged_snapshots.insert((snapshot.run, snapshot.seq));
        Ok(())
    }
}
