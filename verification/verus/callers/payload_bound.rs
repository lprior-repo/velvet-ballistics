const CALLS: [&str; 1] = ["payload_bound::fits_payload"];
#[path = "crates/vb_storage/src/codec/header.rs"]
mod header {
pub fn decode_record_header(
    header: &[u8],
    expected_magic: u32,
    max_payload_len: u32,
) -> Result<RecordHeader, JournalError> {
    decode_with_checksum(header, expected_magic, max_payload_len, crc32c::crc32c)
}

// Delay checksum computation until the whole structural prefix is admitted.
pub(crate) fn decode_with_checksum(
    header: &[u8],
    expected_magic: u32,
    max_payload_len: u32,
    checksum: impl FnOnce(&[u8]) -> u32,
) -> Result<RecordHeader, JournalError> {
    let header = record_header_bytes(header)?;
    let decoded = decode_record_header_unchecked_len(header)?;
    validate_header_fields(&decoded, expected_magic, max_payload_len)?;
    let calculated = checksum(header_prefix_for_crc(header)?);
    validate_header_checksum(calculated, decoded.header_checksum)?;
    Ok(decoded)
}

// Preserve the first structural error. CRC work is only valid after admission.
pub(crate) fn validate_header_fields(
    decoded: &RecordHeader,
    expected_magic: u32,
    max_payload_len: u32,
) -> Result<(), JournalError> {
    validate_magic_and_schema(decoded.magic, expected_magic, decoded.schema_version)?;
    validate_known_kind(decoded.record_kind)?;
    validate_kind_family(decoded.magic, decoded.record_kind)?;
    validate_header_lengths(decoded.header_len, decoded.payload_len, max_payload_len)
}

pub(crate) fn validate_header_checksum(calculated: u32, stored: u32) -> Result<(), JournalError> {
    if calculated != stored {
        return Err(JournalError::HeaderChecksumMismatch);
    }
    Ok(())
}

pub(crate) fn record_header_bytes(header: &[u8]) -> Result<&[u8], JournalError> {
    match header.get(..RECORD_HEADER_BYTES) {
        Some(bytes) => Ok(bytes),
        None => Err(JournalError::UnexpectedEof),
    }
}

pub(crate) fn validate_magic_and_schema(
    found: u32,
    expected: u32,
    version: u16,
) -> Result<(), JournalError> {
    if found != expected {
        return Err(JournalError::BadMagic { found });
    }
    validate_schema_version(version)
}

pub(crate) fn validate_header_lengths(
    header_len: u32,
    payload_len: u32,
    max_payload_len: u32,
) -> Result<(), JournalError> {
    if header_len != RECORD_HEADER_LEN {
        return Err(JournalError::HeaderLengthMismatch { found: header_len });
    }
    if !crate::payload_bound::fits_payload(payload_len, max_payload_len) {
        return Err(JournalError::PayloadTooLarge {
            len: payload_len,
            max: max_payload_len,
        });
    }
    Ok(())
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
    crate::keys::run_event_key(event.run_id(), event.seq())?;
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
