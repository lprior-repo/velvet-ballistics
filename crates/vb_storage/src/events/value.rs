#![forbid(unsafe_code)]
use super::JournalEvent;
use crate::JournalError;
use vb_core::SlotValue;

impl JournalEvent {
    /// Returns the slot value if this is a `SlotWrittenEvent` and a value was captured.
    ///
    /// Returns `Ok(None)` if no value was captured (absent optional payload).
    /// Returns `Ok(Some(slot_value))` if decoding succeeded.
    /// Returns `Err(JournalError::PostcardDecodeFailed(_))` if bytes are corrupt/truncated.
    /// Returns `Err(JournalError::PayloadTooLarge)` if bytes exceed the maximum allowed size.
    #[must_use = "slot_value returns a fallible result that must be handled"]
    pub fn slot_value(&self) -> Result<Option<SlotValue>, JournalError> {
        match self {
            Self::SlotWrittenEvent {
                value: Some(bytes), ..
            } => {
                // First check payload size bounds before attempting decode.
                let max_bytes = crate::constants::MAX_JOURNAL_EVENT_PAYLOAD_BYTES;
                let len_u32 =
                    u32::try_from(bytes.len()).map_err(|_| JournalError::PayloadTooLarge {
                        len: u32::MAX,
                        max: max_bytes,
                    })?;
                if len_u32 > max_bytes {
                    return Err(JournalError::PayloadTooLarge {
                        len: len_u32,
                        max: max_bytes,
                    });
                }
                // Decode with typed error propagation and reject trailing bytes.
                let (slot_value, rest) = postcard::take_from_bytes::<SlotValue>(bytes)
                    .map_err(JournalError::PostcardDecodeFailed)?;
                if !rest.is_empty() {
                    return Err(JournalError::PostcardDecodeFailed(
                        postcard::Error::DeserializeBadEncoding,
                    ));
                }
                Ok(Some(slot_value))
            }
            // Explicit absent branch for optional payloads.
            Self::SlotWrittenEvent { value: None, .. } => Ok(None),
            // Non-SlotWrittenEvent variants have no slot value.
            _ => Ok(None),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::EventSeq;
    use vb_core::{RunId, SlotIdx};

    #[test]
    fn slot_value_decodes_exact_bytes_and_rejects_trailing_bytes()
    -> Result<(), Box<dyn std::error::Error>> {
        let valid_bytes = postcard::to_allocvec(&SlotValue::I64(42))?;
        let valid_event = JournalEvent::SlotWrittenEvent {
            run: RunId::new(1),
            seq: EventSeq::new(1),
            slot: SlotIdx::new(0),
            value: Some(valid_bytes.clone()),
            extra: None,
            attempt: 1,
        };
        assert_eq!(valid_event.slot_value()?, Some(SlotValue::I64(42)));

        let mut trailing_bytes = valid_bytes;
        trailing_bytes.push(0xAA);
        let trailing_event = JournalEvent::SlotWrittenEvent {
            run: RunId::new(1),
            seq: EventSeq::new(2),
            slot: SlotIdx::new(0),
            value: Some(trailing_bytes),
            extra: None,
            attempt: 1,
        };
        assert!(matches!(
            trailing_event.slot_value(),
            Err(JournalError::PostcardDecodeFailed(_))
        ));
        Ok(())
    }
}
