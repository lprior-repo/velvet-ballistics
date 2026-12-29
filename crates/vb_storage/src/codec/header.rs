use crate::codec::validation::{
    validate_kind_family, validate_known_kind, validate_schema_version,
};
use crate::{
    binary::{read_u16, read_u32, read_u64, write_digest, write_u16, write_u32, write_u64},
    constants::{
        CRC_OFFSET, CURRENT_SCHEMA_VERSION, DIGEST_BYTES, RECORD_HEADER_BYTES, RECORD_HEADER_LEN,
    },
    error::JournalError,
    records::RecordKind,
    types::RecordHeader,
};

pub fn encode_record_header(
    magic: u32,
    kind: RecordKind,
    sequence: u64,
    payload: &[u8],
    max_payload_len: u32,
) -> Result<[u8; RECORD_HEADER_BYTES], JournalError> {
    validate_kind_family(magic, kind.id())?;
    let payload_len = super::payload::payload_len_u32(payload.len(), max_payload_len)?;
    build_record_header(magic, kind, sequence, payload, payload_len)
}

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

pub(crate) fn build_record_header(
    magic: u32,
    kind: RecordKind,
    sequence: u64,
    payload: &[u8],
    payload_len: u32,
) -> Result<[u8; RECORD_HEADER_BYTES], JournalError> {
    let mut header = [0_u8; RECORD_HEADER_BYTES];
    write_u32(&mut header, 0, magic)?;
    write_u16(&mut header, 4, CURRENT_SCHEMA_VERSION)?;
    write_u16(&mut header, 6, kind.id())?;
    write_u32(&mut header, 8, RECORD_HEADER_LEN)?;
    write_u32(&mut header, 12, payload_len)?;
    write_u64(&mut header, 16, sequence)?;
    write_digest(&mut header, blake3::hash(payload).as_bytes())?;
    let checksum = crc32c::crc32c(header_prefix_for_crc(&header)?);
    write_u32(&mut header, CRC_OFFSET, checksum)?;
    Ok(header)
}

pub(crate) fn decode_record_header_unchecked_len(
    header: &[u8],
) -> Result<RecordHeader, JournalError> {
    Ok(RecordHeader {
        magic: read_u32(header, 0)?,
        schema_version: read_u16(header, 4)?,
        record_kind: read_u16(header, 6)?,
        header_len: read_u32(header, 8)?,
        payload_len: read_u32(header, 12)?,
        sequence: read_u64(header, 16)?,
        payload_digest: digest_from_header(header)?,
        header_checksum: read_u32(header, CRC_OFFSET)?,
    })
}

pub(crate) fn header_prefix_for_crc(header: &[u8]) -> Result<&[u8], JournalError> {
    header.get(..CRC_OFFSET).ok_or(JournalError::UnexpectedEof)
}

pub(crate) fn digest_from_header(header: &[u8]) -> Result<[u8; DIGEST_BYTES], JournalError> {
    let digest = header
        .get(24..CRC_OFFSET)
        .ok_or(JournalError::UnexpectedEof)?;
    <[u8; DIGEST_BYTES]>::try_from(digest).map_err(|_| JournalError::UnexpectedEof)
}

#[cfg(test)]
mod properties;
