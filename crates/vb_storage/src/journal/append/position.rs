//! Read the durable event and snapshot positions used by the append checks.
use crate::{
    error::JournalError,
    journal::FjallJournal,
    keys::{decode_run_event_key, run_event_key, run_prefix_key},
    snapshots::decode_snapshot_seq,
    types::EventSeq,
};
use fjall::Readable;
use vb_core::RunId;

impl FjallJournal {
    pub(super) fn holds_row_before(&self, run: RunId, seq: EventSeq) -> Result<bool, JournalError> {
        let Some(previous) = seq.get().checked_sub(1) else {
            return Ok(false);
        };
        let key = run_event_key(run, EventSeq::new(previous))?;
        Ok(self.events.contains_key(key)?)
    }

    pub(super) fn latest_snapshot_seq(&self, run: RunId) -> Result<Option<u64>, JournalError> {
        let view = self.database.snapshot();
        let Some(row) = self.latest_snapshot_row(&view, run) else {
            return Ok(None);
        };
        let seq = decode_snapshot_seq(row.key()?.as_ref(), run)?;
        Ok(Some(seq.get()))
    }

    pub(super) fn next_free_seq(
        &self,
        run: RunId,
        snapshot: Option<u64>,
    ) -> Result<EventSeq, JournalError> {
        let view = self.database.snapshot();
        match view.prefix(&self.events, run_prefix_key(run)?).next_back() {
            Some(row) => crate::codec::next_seq(decode_run_event_key(row.key()?.as_ref(), run)?.1),
            None => match snapshot {
                Some(last) => crate::codec::next_seq(EventSeq::new(last)),
                None => Ok(EventSeq::ZERO),
            },
        }
    }
}
