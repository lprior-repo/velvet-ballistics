#![cfg(kani)]
#![forbid(unsafe_code)]

use crate::codec::decode_record_header;
use crate::constants::{CURRENT_SCHEMA_VERSION, MAGIC_JOURNAL_EVENT, RECORD_HEADER_LEN};
use crate::error::JournalError;

fn journal_record_kind_or_default(candidate: u16) -> u16 {
    if matches!(candidate, 10..=29 | 31..=39 | 41 | 43..=49 | 51 | 54..=57) {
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
    let version: u16 = kani::any();
    if version > CURRENT_SCHEMA_VERSION {
        let result = core::mem::ManuallyDrop::new(
            crate::codec::validation::validate_schema_version(version),
        );
        assert!(matches!(
            &*result,
            Err(JournalError::UnsupportedSchemaVersion { version: found }) if *found == version
        ));
    }
}

#[kani::proof]
#[kani::unwind(2)]
pub fn vb_u8gi_storage_decode_order_unknown_kind() {
    let kind: u16 = kani::any();
    let found = crate::codec::validation::unknown_record_kind_value(kind);
    if matches!(kind, 1..=4 | 10..=51 | 54..=57) {
        assert_eq!(found, None);
    } else {
        assert_eq!(found, Some(kind));
    }
}
#[kani::proof]
#[kani::unwind(2)]
pub fn vb_u8gi_storage_decode_order_family_mismatch() {
    let kind: u16 = kani::any();
    if !matches!(kind, 1..=4 | 30 | 40 | 42 | 50) {
        return;
    }
    let result = core::mem::ManuallyDrop::new(crate::codec::validation::validate_kind_family(
        MAGIC_JOURNAL_EVENT,
        kind,
    ));
    assert!(matches!(
        &*result,
        Err(JournalError::RecordKindFamilyMismatch { magic: MAGIC_JOURNAL_EVENT, kind: actual }) if *actual == kind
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
