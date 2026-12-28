#![forbid(unsafe_code)]
use super::JournalEvent;
use crate::JournalError;
use vb_core::SlotValue;

impl JournalEvent {
    #[must_use = "slot_value returns a fallible result that must be handled"]
    pub fn slot_value(&self) -> Result<Option<SlotValue>, JournalError> {
        match self {
            Self::SlotWrittenEvent {
                value: Some(bytes), ..
            } => {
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
                let (slot_value, rest) = postcard::take_from_bytes::<SlotValue>(bytes)
                    .map_err(JournalError::PostcardDecodeFailed)?;
                if !rest.is_empty() {
                    return Err(JournalError::PostcardDecodeFailed(
                        postcard::Error::DeserializeBadEncoding,
                    ));
                }
                Ok(Some(slot_value))
            }
            Self::SlotWrittenEvent { value: None, .. } => Ok(None),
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
        check_assert_eq!(valid_event.slot_value()?, Some(SlotValue::I64(42)));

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
        check_condition!(matches!(
            trailing_event.slot_value(),
            Err(JournalError::PostcardDecodeFailed(_))
        ));
        Ok(())
    }
}

#[test]
fn slot_payload_exact_consumption() -> Result<(), Box<dyn std::error::Error>> {
    let decode = |bytes| {
        JournalEvent::SlotWrittenEvent {
            run: vb_core::RunId::new(1),
            seq: crate::EventSeq::new(1),
            slot: vb_core::SlotIdx::new(0),
            value: Some(bytes),
            extra: None,
            attempt: 1,
        }
        .slot_value()
    };
    for n in [i64::MIN, -128, -1, 0, 127, 128, i64::MAX] {
        let value = SlotValue::I64(n);
        let bytes = postcard::to_allocvec(&value)?;
        if decode(bytes.clone())? != Some(value) {
            return Err("slot value".into());
        }
        for suffix in 0..=u8::MAX {
            let mut extra = bytes.clone();
            extra.push(suffix);
            if decode(extra).is_ok() {
                return Err("trailing slot byte".into());
            }
        }
    }
    let limit = usize::try_from(crate::constants::MAX_JOURNAL_EVENT_PAYLOAD_BYTES)?;
    if !matches!(
        decode(vec![0; limit + 1]),
        Err(JournalError::PayloadTooLarge { .. })
    ) {
        return Err("slot cap".into());
    }
    Ok(())
}
