use crate::{
    RecordKind,
    codec::{decode_journal_event, encode_record},
    constants::{
        MAGIC_INDEX_RECORD, MAGIC_JOURNAL_EVENT, MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
        MAX_RUN_INPUT_BYTES,
    },
    error::JournalError,
    events::JournalEvent,
    inputs::RunInputsRecord,
    journal::FjallJournal,
    keys::{run_event_key, run_header_key},
    types::EventSeq,
};

use std::collections::{HashMap, HashSet};
use vb_core::RunId;

pub(super) fn stage_queued_event(
    owned_batch: &mut fjall::OwnedWriteBatch,
    journal: &FjallJournal,
    event: &JournalEvent,
    staged_keys: &mut HashSet<[u8; crate::constants::JOURNAL_KEY_BYTES]>,
    max_payload_bytes: u32,
) -> Result<(), JournalError> {
    let key = run_event_key(event.run_id(), event.seq())?;
    if let Some(existing_bytes) = journal.events.get(key.as_slice())? {
        let (_, existing) = decode_journal_event(
            existing_bytes.as_ref(),
            MAGIC_JOURNAL_EVENT,
            MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
        )?;
        if existing == *event {
            return Ok(());
        }
        return Err(JournalError::DuplicateEvent {
            run: event.run_id(),
            seq: event.seq(),
        });
    }
    journal.check_append_baseline(event.run_id(), event.seq())?;
    let previous_staged = match event.seq().get().checked_sub(1) {
        Some(row) => staged_keys.contains(&run_event_key(event.run_id(), EventSeq::new(row))?),
        None => false,
    };
    if !staged_keys.insert(key) {
        return Err(JournalError::DuplicateStagedKey {
            run: event.run_id(),
            seq: event.seq(),
        });
    }
    journal.check_append_place(event.run_id(), event.seq(), previous_staged)?;
    let value = encode_record(
        MAGIC_JOURNAL_EVENT,
        event.record_kind(),
        event.seq().get(),
        event,
        max_payload_bytes,
    )?;
    journal.stage_recovery_index_ops(owned_batch, event)?;
    owned_batch.insert(&journal.events, key, value);
    Ok(())
}

pub(super) fn stage_queued_inputs<'a>(
    owned_batch: &mut fjall::OwnedWriteBatch,
    journal: &FjallJournal,
    inputs: &'a RunInputsRecord,
    staged_inputs: &mut HashMap<RunId, &'a RunInputsRecord>,
) -> Result<(), JournalError> {
    if let Some(staged) = staged_inputs.get(&inputs.run()) {
        return if *staged == inputs {
            Ok(())
        } else {
            Err(JournalError::PayloadDigestMismatch)
        };
    }
    stage_queued_input_row(owned_batch, journal, inputs)?;
    staged_inputs.insert(inputs.run(), inputs);
    Ok(())
}

fn stage_queued_input_row(
    owned_batch: &mut fjall::OwnedWriteBatch,
    journal: &FjallJournal,
    inputs: &RunInputsRecord,
) -> Result<(), JournalError> {
    if let Some(existing) = journal.run_inputs(inputs.run())? {
        return if existing == *inputs {
            Ok(())
        } else {
            Err(JournalError::PayloadDigestMismatch)
        };
    }
    let key = run_header_key(inputs.run())?;
    let value = encode_record(
        MAGIC_INDEX_RECORD,
        RecordKind::RunInputs,
        inputs.run().get(),
        inputs,
        MAX_RUN_INPUT_BYTES,
    )?;
    owned_batch.insert(&journal.run_inputs, key, value);
    Ok(())
}
