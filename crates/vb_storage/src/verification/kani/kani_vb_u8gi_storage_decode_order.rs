#![cfg(kani)]
#![forbid(unsafe_code)]

use crate::codec::header::{validate_header_lengths, validate_magic_and_schema};
use crate::constants::{CURRENT_SCHEMA_VERSION, MAGIC_JOURNAL_EVENT, RECORD_HEADER_LEN};
use crate::error::JournalError;
use core::mem::ManuallyDrop;

// Full decoder ordering is replayed by journal_decode_replays_tlc_fault_pairs.
// These scalar decisions cannot construct an owning JournalError.
#[kani::proof]
#[kani::unwind(1)]
pub fn vb_u8gi_storage_decode_order_bad_magic() {
    let magic = kani::any();
    if magic != MAGIC_JOURNAL_EVENT {
        let result = ManuallyDrop::new(validate_magic_and_schema(
            magic,
            MAGIC_JOURNAL_EVENT,
            kani::any(),
        ));
        assert!(matches!(*result, Err(JournalError::BadMagic { found }) if found == magic));
    }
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
    let header = kani::any();
    if header != RECORD_HEADER_LEN {
        let result = ManuallyDrop::new(validate_header_lengths(header, kani::any(), kani::any()));
        assert!(
            matches!(*result, Err(JournalError::HeaderLengthMismatch { found }) if found == header)
        );
    }
}

#[kani::proof]
#[kani::unwind(1)]
pub fn vb_u8gi_storage_decode_order_payload_too_large() {
    let size = kani::any();
    let limit = kani::any();
    if size > limit {
        let result = ManuallyDrop::new(validate_header_lengths(RECORD_HEADER_LEN, size, limit));
        assert!(
            matches!(*result, Err(JournalError::PayloadTooLarge { len, max }) if len == size && max == limit)
        );
    }
}
