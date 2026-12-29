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

impl FjallJournal {
    /// Replace a test dispatch or completion with its stable-tag, pre-fencing layout.
    /// The event owner and ticket owner stay independent for corruption controls.
    pub fn inject_pre_fencing_ticket(
        &self,
        event: &crate::JournalEvent,
    ) -> Result<(), JournalError> {
        let value = pre_fencing_record(event)?;
        let key = run_event_key(event.run_id(), event.seq())?;
        if !self.events.contains_key(key)? {
            return Err(JournalError::InvalidEvent);
        }
        self.events.insert(key, value)?;
        Ok(())
    }
}

fn pre_fencing_head(
    tag: u16,
    event: &crate::JournalEvent,
    ticket: &vb_core::ActionTicket,
) -> impl serde::Serialize + use<> {
    let old = (
        ticket.run,
        ticket.step,
        ticket.seq,
        ticket.action,
        ticket.run_attempt,
        ticket.attempt,
        ticket.idempotency_key,
        ticket.capacity,
    );
    (tag, event.run_id(), event.seq(), old)
}

fn pre_fencing_record(event: &crate::JournalEvent) -> Result<Vec<u8>, JournalError> {
    use crate::JournalEvent as E;
    let kind = event.record_kind();
    let seq = event.seq().get();
    let magic = MAGIC_JOURNAL_EVENT;
    let max = MAX_JOURNAL_EVENT_PAYLOAD_BYTES;
    match event {
        E::ActionScheduledTicket {
            ticket,
            input,
            output,
            action_abi_digest,
            ..
        } => {
            let head = pre_fencing_head(34, event, ticket);
            encode_record(
                magic,
                kind,
                seq,
                &(head, input, output, action_abi_digest),
                max,
            )
        }
        E::ActionCompletedEnvelope { ticket, .. } => {
            let head = pre_fencing_head(35, event, ticket);
            let tail = completion_fields(event)?;
            encode_record(magic, kind, seq, &(head, tail), max)
        }
        _ => Err(JournalError::InvalidEvent),
    }
}

fn completion_fields(
    event: &crate::JournalEvent,
) -> Result<impl serde::Serialize + '_, JournalError> {
    let crate::JournalEvent::ActionCompletedEnvelope {
        output,
        outcome,
        value,
        encoded_len,
        taint,
        value_digest,
        action_abi_digest,
        ..
    } = event
    else {
        return Err(JournalError::InvalidEvent);
    };
    Ok((
        output,
        outcome,
        value,
        encoded_len,
        taint,
        value_digest,
        action_abi_digest,
    ))
}
