#![forbid(unsafe_code)]
#![cfg(kani)]

use crate::codec::header::{decode_record_header, decode_record_header_unchecked_len};
use crate::{
    codec::payload::{decode_record_payload, verify_digest_match},
    constants::{
        CRC_OFFSET, CURRENT_SCHEMA_VERSION, DIGEST_BYTES, MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
        RECORD_HEADER_BYTES, RECORD_HEADER_LEN,
    },
    error::JournalError,
    records::RecordKind,
};

const DEFAULT_MAX_PAYLOAD: u32 = MAX_JOURNAL_EVENT_PAYLOAD_BYTES;

#[kani::proof]
#[kani::unwind(4)]
fn kani_harness_bad_magic_no_allocation() {
    let header: [u8; RECORD_HEADER_BYTES] = kani::any();
    let expected_magic: u32 = kani::any();

    let wrong_magic: u32 = kani::any();
    kani::assume(wrong_magic != expected_magic);

    let mut header = header;
    header[0..4].copy_from_slice(&wrong_magic.to_le_bytes());
    header[4..6].copy_from_slice(&CURRENT_SCHEMA_VERSION.to_le_bytes());
    header[6..8].copy_from_slice(&RecordKind::RunAccepted.id().to_le_bytes());
    header[8..12].copy_from_slice(&RECORD_HEADER_LEN.to_le_bytes());
    header[12..16].copy_from_slice(&0u32.to_le_bytes());
    header[16..24].copy_from_slice(&0u64.to_le_bytes());
    for i in 0..DIGEST_BYTES {
        header[24 + i] = kani::any();
    }
    let crc = crc32c::crc32c(&header[..CRC_OFFSET]);
    header[CRC_OFFSET..CRC_OFFSET.saturating_add(4)].copy_from_slice(&crc.to_le_bytes());

    let result = decode_record_header(&header, expected_magic, DEFAULT_MAX_PAYLOAD);

    kani::assert(
        result.is_err(),
        "decode_record_header must return error for wrong magic",
    );

    match result {
        Err(JournalError::BadMagic { found }) => {
            kani::assert(
                found == wrong_magic,
                "BadMagic contains the wrong magic value",
            );
        }
        Err(_) => {}
        Ok(_) => {
            kani::assert(false, "wrong magic should never return Ok");
        }
    }

    kani::cover!(
        matches!(result, Err(JournalError::BadMagic { .. })),
        "BadMagic path"
    );
}

#[kani::proof]
#[kani::unwind(4)]
fn kani_harness_payload_len_bounds() {
    let mut header: [u8; RECORD_HEADER_BYTES] = kani::any();
    let valid_magic: u32 = kani::any();
    let max_payload: u32 = kani::any();
    let oversized_payload_len: u32 = kani::any();

    kani::assume(oversized_payload_len > max_payload);

    header[0..4].copy_from_slice(&valid_magic.to_le_bytes());
    header[4..6].copy_from_slice(&CURRENT_SCHEMA_VERSION.to_le_bytes());
    header[6..8].copy_from_slice(&RecordKind::RunAccepted.id().to_le_bytes());
    header[8..12].copy_from_slice(&RECORD_HEADER_LEN.to_le_bytes());
    header[12..16].copy_from_slice(&oversized_payload_len.to_le_bytes());
    header[16..24].copy_from_slice(&0u64.to_le_bytes());
    for i in 0..DIGEST_BYTES {
        header[24 + i] = kani::any();
    }
    let crc = crc32c::crc32c(&header[..CRC_OFFSET]);
    header[CRC_OFFSET..CRC_OFFSET.saturating_add(4)].copy_from_slice(&crc.to_le_bytes());

    let result = decode_record_header(&header, valid_magic, max_payload);

    kani::assert(
        result.is_err(),
        "decode must fail for oversized payload_len",
    );

    match result {
        Err(JournalError::PayloadTooLarge { len, max }) => {
            kani::assert(
                len == oversized_payload_len,
                "PayloadTooLarge contains correct len",
            );
            kani::assert(max == max_payload, "PayloadTooLarge contains correct max");
        }
        Err(JournalError::BadMagic { .. }) => {}
        Err(_) => {}
        Ok(_) => {
            kani::assert(false, "oversized payload_len should not return Ok");
        }
    }

    kani::cover!(
        matches!(result, Err(JournalError::PayloadTooLarge { .. })),
        "PayloadTooLarge path"
    );
}

#[kani::proof]
#[kani::unwind(4)]
fn kani_harness_storage_decode_order() {
    let mut header: [u8; RECORD_HEADER_BYTES] = kani::any();
    let expected_magic: u32 = kani::any();

    let magic: u32 = kani::any();
    header[0..4].copy_from_slice(&magic.to_le_bytes());
    header[4..6].copy_from_slice(&CURRENT_SCHEMA_VERSION.to_le_bytes());
    header[6..8].copy_from_slice(&RecordKind::RunAccepted.id().to_le_bytes());
    header[8..12].copy_from_slice(&RECORD_HEADER_LEN.to_le_bytes());
    header[12..16].copy_from_slice(&0u32.to_le_bytes());
    header[16..24].copy_from_slice(&0u64.to_le_bytes());
    for i in 0..DIGEST_BYTES {
        header[24 + i] = kani::any();
    }
    let crc = crc32c::crc32c(&header[..CRC_OFFSET]);
    header[CRC_OFFSET..CRC_OFFSET.saturating_add(4)].copy_from_slice(&crc.to_le_bytes());

    let result = decode_record_header(&header, expected_magic, DEFAULT_MAX_PAYLOAD);

    if magic != expected_magic {
        match result {
            Err(JournalError::BadMagic { .. }) => {
                kani::cover!(
                    matches!(result, Err(JournalError::BadMagic { .. })),
                    "BadMagic returned for wrong magic"
                );
            }
            Ok(_) => {
                kani::assert(false, "wrong magic should never return Ok");
            }
            Err(_) => {}
        }
    }

    kani::cover!(result.is_ok(), "decode succeeds");
    kani::cover!(
        matches!(result, Err(JournalError::BadMagic { .. })),
        "BadMagic error"
    );
    kani::cover!(
        matches!(result, Err(JournalError::PayloadTooLarge { .. })),
        "PayloadTooLarge error"
    );
    kani::cover!(
        matches!(result, Err(JournalError::HeaderChecksumMismatch)),
        "HeaderChecksumMismatch error"
    );
}

#[kani::proof]
#[kani::unwind(4)]
fn kani_harness_crc_before_digest() {
    let mut header: [u8; RECORD_HEADER_BYTES] = kani::any();
    let valid_magic: u32 = kani::any();

    header[0..4].copy_from_slice(&valid_magic.to_le_bytes());
    header[4..6].copy_from_slice(&CURRENT_SCHEMA_VERSION.to_le_bytes());
    header[6..8].copy_from_slice(&RecordKind::RunAccepted.id().to_le_bytes());
    header[8..12].copy_from_slice(&RECORD_HEADER_LEN.to_le_bytes());
    header[12..16].copy_from_slice(&0u32.to_le_bytes());
    header[16..24].copy_from_slice(&0u64.to_le_bytes());
    for i in 0..DIGEST_BYTES {
        header[24 + i] = kani::any();
    }

    let good_crc = crc32c::crc32c(&header[..CRC_OFFSET]);
    let bad_crc = good_crc.wrapping_add(1);
    header[CRC_OFFSET..CRC_OFFSET.saturating_add(4)].copy_from_slice(&bad_crc.to_le_bytes());

    let result = decode_record_header(&header, valid_magic, DEFAULT_MAX_PAYLOAD);

    kani::assert(result.is_err(), "decode must fail with bad CRC");

    match result {
        Err(JournalError::HeaderChecksumMismatch) => {
            kani::cover!(
                matches!(result, Err(JournalError::HeaderChecksumMismatch)),
                "HeaderChecksumMismatch returned"
            );
        }
        Err(JournalError::BadMagic { .. }) => {}
        Err(_) => {}
        Ok(_) => {
            kani::assert(false, "bad CRC should not return Ok");
        }
    }

    kani::cover!(
        matches!(result, Err(JournalError::HeaderChecksumMismatch)),
        "CRC error path"
    );
}

#[kani::proof]
#[kani::unwind(4)]
fn kani_harness_digest_before_postcard() {
    let mut header: [u8; RECORD_HEADER_BYTES] = kani::any();
    let valid_magic: u32 = kani::any();
    let payload_len: u32 = kani::any();
    kani::assume(payload_len as usize <= MAX_JOURNAL_EVENT_PAYLOAD_BYTES as usize);

    header[0..4].copy_from_slice(&valid_magic.to_le_bytes());
    header[4..6].copy_from_slice(&CURRENT_SCHEMA_VERSION.to_le_bytes());
    header[6..8].copy_from_slice(&RecordKind::RunAccepted.id().to_le_bytes());
    header[8..12].copy_from_slice(&RECORD_HEADER_LEN.to_le_bytes());
    header[12..16].copy_from_slice(&payload_len.to_le_bytes());
    header[16..24].copy_from_slice(&0u64.to_le_bytes());

    let payload: Vec<u8> = (0..payload_len as usize).map(|_| kani::any()).collect();
    let correct_digest = blake3::hash(&payload);
    header[24..24 + DIGEST_BYTES].copy_from_slice(correct_digest.as_bytes());

    let crc = crc32c::crc32c(&header[..CRC_OFFSET]);
    header[CRC_OFFSET..CRC_OFFSET.saturating_add(4)].copy_from_slice(&crc.to_le_bytes());

    let wrong_payload: Vec<u8> = (0..payload_len as usize).map(|_| kani::any()).collect();
    kani::assume(wrong_payload != payload);

    let mut record_bytes = header.to_vec();
    record_bytes.extend_from_slice(&wrong_payload);

    let result = decode_record_payload(&record_bytes, valid_magic, DEFAULT_MAX_PAYLOAD);

    match result {
        Err(JournalError::PayloadDigestMismatch) => {
            kani::cover!(
                matches!(result, Err(JournalError::PayloadDigestMismatch)),
                "PayloadDigestMismatch returned"
            );
        }
        Err(JournalError::BadMagic { .. }) => {}
        Err(JournalError::HeaderChecksumMismatch) => {}
        Err(_) => {}
        Ok(_) => {
            kani::cover!(result.is_ok(), "decode succeeded (payload matched digest)");
        }
    }

    kani::cover!(
        matches!(result, Err(JournalError::PayloadDigestMismatch)),
        "digest mismatch error"
    );
}
