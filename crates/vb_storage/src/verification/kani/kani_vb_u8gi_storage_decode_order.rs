#![cfg(kani)]
#![forbid(unsafe_code)]

use crate::codec::decode_record_header;
use crate::constants::{CURRENT_SCHEMA_VERSION, MAGIC_JOURNAL_EVENT, RECORD_HEADER_LEN};
use crate::error::JournalError;

fn unknown_record_kind_or_default(candidate: u16) -> u16 {
    if matches!(candidate, 1 | 2 | 3 | 10..=29 | 30..=35 | 40 | 50) {
        36
    } else {
        candidate
    }
}

fn journal_record_kind_or_default(candidate: u16) -> u16 {
    if matches!(candidate, 10..=29 | 31..=35) {
        candidate
    } else {
        10
    }
}

#[kani::proof]
#[kani::unwind(2)]
pub fn vb_u8gi_storage_decode_order_bad_magic() {
    let header: [u8; 60] = kani::any();
    let max_payload_len: u32 = kani::any();
    let bad_magic: u32 = kani::any();
    kani::assume(bad_magic != MAGIC_JOURNAL_EVENT);
    let mut header = header;
    header[0..4].copy_from_slice(&bad_magic.to_le_bytes());
    header[4..6].copy_from_slice(&CURRENT_SCHEMA_VERSION.to_le_bytes());
    header[6..8].copy_from_slice(&10u16.to_le_bytes());
    header[8..12].copy_from_slice(&RECORD_HEADER_LEN.to_le_bytes());

    let result = decode_record_header(&header, MAGIC_JOURNAL_EVENT, max_payload_len);
    assert!(matches!(result, Err(JournalError::BadMagic { .. })));
}

#[kani::proof]
#[kani::unwind(2)]
pub fn vb_u8gi_storage_decode_order_bad_version() {
    let mut header: [u8; 60] = kani::any();
    let max_payload_len: u32 = kani::any();
    header[0..4].copy_from_slice(&MAGIC_JOURNAL_EVENT.to_le_bytes());
    let bad_version = CURRENT_SCHEMA_VERSION
        .checked_add(1)
        .unwrap_or(CURRENT_SCHEMA_VERSION + 1);
    header[4..6].copy_from_slice(&bad_version.to_le_bytes());
    header[6..8].copy_from_slice(&10u16.to_le_bytes());
    header[8..12].copy_from_slice(&RECORD_HEADER_LEN.to_le_bytes());

    let result = decode_record_header(&header, MAGIC_JOURNAL_EVENT, max_payload_len);
    assert!(matches!(
        result,
        Err(JournalError::UnsupportedSchemaVersion { .. })
    ));
}

#[kani::proof]
#[kani::unwind(2)]
pub fn vb_u8gi_storage_decode_order_unknown_kind() {
    let mut header: [u8; 60] = kani::any();
    let max_payload_len: u32 = kani::any();
    header[0..4].copy_from_slice(&MAGIC_JOURNAL_EVENT.to_le_bytes());
    header[4..6].copy_from_slice(&CURRENT_SCHEMA_VERSION.to_le_bytes());
    let invalid_kind = unknown_record_kind_or_default(kani::any());
    header[6..8].copy_from_slice(&invalid_kind.to_le_bytes());
    header[8..12].copy_from_slice(&RECORD_HEADER_LEN.to_le_bytes());

    let result = decode_record_header(&header, MAGIC_JOURNAL_EVENT, max_payload_len);
    assert!(matches!(
        result,
        Err(JournalError::UnknownRecordKind { .. })
    ));
}
#[kani::proof]
#[kani::unwind(2)]
pub fn vb_u8gi_storage_decode_order_family_mismatch() {
    let mut header: [u8; 60] = kani::any();
    let max_payload_len: u32 = kani::any();
    header[0..4].copy_from_slice(&MAGIC_JOURNAL_EVENT.to_le_bytes());
    header[4..6].copy_from_slice(&CURRENT_SCHEMA_VERSION.to_le_bytes());
    let kind: u16 = kani::any();
    kani::assume(matches!(kind, 1 | 2 | 3 | 30 | 40 | 50));
    header[6..8].copy_from_slice(&kind.to_le_bytes());
    header[8..12].copy_from_slice(&RECORD_HEADER_LEN.to_le_bytes());
    let payload_len: u32 = kani::any();
    kani::assume(payload_len <= max_payload_len);
    header[12..16].copy_from_slice(&payload_len.to_le_bytes());

    let result = decode_record_header(&header, MAGIC_JOURNAL_EVENT, max_payload_len);
    assert!(matches!(
        result,
        Err(JournalError::RecordKindFamilyMismatch { .. })
    ));
}

#[kani::proof]
#[kani::unwind(2)]
pub fn vb_u8gi_storage_decode_order_bad_header_len() {
    let mut header: [u8; 60] = kani::any();
    let max_payload_len: u32 = kani::any();
    header[0..4].copy_from_slice(&MAGIC_JOURNAL_EVENT.to_le_bytes());
    header[4..6].copy_from_slice(&CURRENT_SCHEMA_VERSION.to_le_bytes());
    let kind = journal_record_kind_or_default(kani::any());
    header[6..8].copy_from_slice(&kind.to_le_bytes());
    let bad_header_len: u32 = kani::any();
    kani::assume(bad_header_len != RECORD_HEADER_LEN);
    header[8..12].copy_from_slice(&bad_header_len.to_le_bytes());
    let payload_len: u32 = kani::any();
    kani::assume(payload_len <= max_payload_len);
    header[12..16].copy_from_slice(&payload_len.to_le_bytes());

    let result = decode_record_header(&header, MAGIC_JOURNAL_EVENT, max_payload_len);
    assert!(matches!(
        result,
        Err(JournalError::HeaderLengthMismatch { .. })
    ));
}

#[kani::proof]
#[kani::unwind(2)]
pub fn vb_u8gi_storage_decode_order_payload_too_large() {
    let mut header: [u8; 60] = kani::any();
    let max_payload_len: u32 = kani::any();
    header[0..4].copy_from_slice(&MAGIC_JOURNAL_EVENT.to_le_bytes());
    header[4..6].copy_from_slice(&CURRENT_SCHEMA_VERSION.to_le_bytes());
    let kind = journal_record_kind_or_default(kani::any());
    header[6..8].copy_from_slice(&kind.to_le_bytes());
    header[8..12].copy_from_slice(&RECORD_HEADER_LEN.to_le_bytes());
    let payload_len: u32 = kani::any();
    kani::assume(payload_len > max_payload_len);
    header[12..16].copy_from_slice(&payload_len.to_le_bytes());

    let result = decode_record_header(&header, MAGIC_JOURNAL_EVENT, max_payload_len);
    assert!(matches!(result, Err(JournalError::PayloadTooLarge { .. })));
}
