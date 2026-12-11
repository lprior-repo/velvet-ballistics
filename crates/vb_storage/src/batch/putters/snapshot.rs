#![forbid(unsafe_code)]
use crate::batch::types::JournalWriteBatch;
use crate::codec::encode_record;
use crate::constants::{MAGIC_SNAPSHOT, MAX_SNAPSHOT_BYTES};
use crate::error::JournalError;
use crate::keys::run_snapshot_key;
use crate::records::RecordKind;
use crate::recovery::RunSnapshot;

impl<'j> JournalWriteBatch<'j> {
    /// Inserts a run snapshot record into the batch.
    ///
    /// **TEST-ONLY (vb-o6qcf.4 / master §49 Crash-Consistency Rule).**
    /// This method is gated behind `#[cfg(test)]` so it cannot appear in
    /// the production public API. Unlike [`crate::snapshots::FjallJournal::put_snapshot`],
    /// this batch putter stages the snapshot into the `OwnedWriteBatch`
    /// **without** `PersistMode::SyncAll`; durability here depends on the
    /// caller invoking [`Self::strict`] / a strict commit. A non-strict
    /// commit would let `latest_durable_snapshot_seq` name a snapshot the
    /// WAL has not flushed, and a subsequent trim would delete the
    /// pre-snapshot events that snapshot was meant to cover — the exact
    /// b09dm bug class. The type system must make that path
    /// unreachable in production, not a "no production caller" convention
    /// (Holzman Rule 5: invariants live in types). Production writes a
    /// snapshot only via [`crate::snapshots::FjallJournal::put_snapshot`],
    /// which commits the insert and the `SyncAll` barrier atomically.
    ///
    /// Mirrors the abort-flag contract of [`Self::put_workflow_source`]
    /// and [`Self::put_blob`]: every fallible step sets
    /// `self.aborted = true` before propagating the typed error, so a
    /// subsequent `commit()` cannot persist a partial batch.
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
        Ok(())
    }
}
