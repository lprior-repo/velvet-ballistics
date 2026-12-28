use crate::{
    codec::encode_record,
    constants::{MAGIC_JOURNAL_EVENT, MAX_JOURNAL_EVENT_PAYLOAD_BYTES},
    error::JournalError,
    journal::FjallJournal,
    keys::run_event_key,
    types::EventSeq,
};

impl FjallJournal {
    pub fn inject_raw_event(
        &self,
        run: vb_core::RunId,
        seq: EventSeq,
        kind: crate::records::RecordKind,
        payload: &[u8],
    ) -> Result<(), JournalError> {
        let key = run_event_key(run, seq)?;
        let value = encode_record(
            MAGIC_JOURNAL_EVENT,
            kind,
            seq.get(),
            &payload,
            MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
        )?;
        self.events.insert(key.to_vec(), value)?;
        Ok(())
    }

    pub fn inject_seq_gap(
        &self,
        run: vb_core::RunId,
        gap_seq: EventSeq,
    ) -> Result<(), JournalError> {
        let key = run_event_key(run, gap_seq)?;
        let value = encode_record(
            MAGIC_JOURNAL_EVENT,
            crate::records::RecordKind::RunCancelled,
            gap_seq.get(),
            &(),
            MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
        )?;
        self.events.insert(key.to_vec(), value)?;
        Ok(())
    }

    /// Overwrites the retained inputs of one run with bytes that are no record.
    pub fn inject_damaged_run_inputs(&self, run: vb_core::RunId) -> Result<(), JournalError> {
        let key = crate::keys::run_header_key(run)?;
        self.run_inputs.insert(key.to_vec(), [0_u8; 40])?;
        Ok(())
    }
}
