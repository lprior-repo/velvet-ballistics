const CALLS: [&str; 1] = ["payload_bound::fits_payload"];
#[path = "crates/vb_storage/src/codec/header.rs"]
mod header {
pub fn decode_record_header(
    header: &[u8],
    expected_magic: u32,
    max_payload_len: u32,
) -> Result<RecordHeader, JournalError> {
    let header = header
        .get(..RECORD_HEADER_BYTES)
        .ok_or(JournalError::UnexpectedEof)?;
    let decoded = decode_record_header_unchecked_len(header)?;
    if decoded.magic != expected_magic {
        return Err(JournalError::BadMagic {
            found: decoded.magic,
        });
    }
    validate_schema_version(decoded.schema_version)?;
    validate_known_kind(decoded.record_kind)?;
    validate_kind_family(decoded.magic, decoded.record_kind)?;
    if decoded.header_len != RECORD_HEADER_LEN {
        return Err(JournalError::HeaderLengthMismatch {
            found: decoded.header_len,
        });
    }
    if !crate::payload_bound::fits_payload(decoded.payload_len, max_payload_len) {
        return Err(JournalError::PayloadTooLarge {
            len: decoded.payload_len,
            max: max_payload_len,
        });
    }
    if crc32c::crc32c(header_prefix_for_crc(header)?) != decoded.header_checksum {
        return Err(JournalError::HeaderChecksumMismatch);
    }
    Ok(decoded)
}
}
#[path = "crates/vb_storage/src/codec/payload.rs"]
mod payload {
pub(crate) fn payload_len_u32(len: usize, max: u32) -> Result<u32, JournalError> {
    let payload_len = u32::try_from(len).map_err(|_| JournalError::PayloadTooLarge {
        len: 4_294_967_295,
        max,
    })?;
    if !crate::payload_bound::fits_payload(payload_len, max) {
        return Err(JournalError::PayloadTooLarge {
            len: payload_len,
            max,
        });
    }
    Ok(payload_len)
}
}
#[path = "crates/vb_storage/src/queue/writer.rs"]
mod endpoint_check_event_payload_size {
pub(super) fn check_event_payload_size(
    event: &JournalEvent,
    max_payload_bytes: u32,
) -> Result<u64, JournalError> {
    if event.run_id().get() == 0 {
        return Err(JournalError::InvalidRunId {
            run: event.run_id(),
        });
    }
    if !event.has_valid_attempt() {
        return Err(JournalError::InvalidEvent);
    }
    let size = postcard::experimental::serialized_size(event).map_err(JournalError::Encode)?;
    crate::codec::payload::payload_len_u32(size, max_payload_bytes)?;
    u64::try_from(size)
        .map_err(|_| JournalError::SequenceOverflow)?
        .checked_add(u64::from(crate::constants::RECORD_HEADER_LEN))
        .ok_or(JournalError::SequenceOverflow)
}
}
#[path = "crates/vb_storage/src/inputs/owned/record.rs"]
mod endpoint_validate_encoded_size {
impl OwnedRunInputsRecordV1 {
    fn validate_encoded_size(&self) -> Result<(), JournalError> {
        codec::encode_record(
            MAGIC_INDEX_RECORD,
            RecordKind::RunOwnedInputs,
            self.run().get(),
            self,
            MAX_RUN_INPUT_BYTES,
        )
        .map(drop)
    }
}
}
