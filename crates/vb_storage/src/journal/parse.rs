use crate::{
    codec::decode_journal_event,
    constants::{MAGIC_JOURNAL_EVENT, MAX_JOURNAL_EVENT_PAYLOAD_BYTES},
    error::JournalError,
    events::JournalEvent,
};

pub fn parse_event(data: &[u8]) -> Result<JournalEvent, JournalError> {
    let (_, event) =
        decode_journal_event(data, MAGIC_JOURNAL_EVENT, MAX_JOURNAL_EVENT_PAYLOAD_BYTES)?;
    Ok(event)
}
