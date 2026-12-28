#![cfg(kani)]
#![forbid(unsafe_code)]

use crate::codec::header::{validate_header_lengths, validate_magic_and_schema};
use crate::codec::validation::validate_known_kind;
use crate::constants::{CURRENT_SCHEMA_VERSION, MAGIC_JOURNAL_EVENT, RECORD_HEADER_LEN};
use crate::error::JournalError;
use core::mem::ManuallyDrop;

// Prove the values carried by each production error, independently of CRC and
// wire decoding. These gates return only scalar errors, never owned data.
#[kani::proof]
#[kani::unwind(2)]
pub fn vb_u8gi_storage_numeric_fields_arbitrary() {
    let found: u32 = kani::any();
    let version: u16 = kani::any();
    let kind: u16 = kani::any();
    let max: u32 = kani::any();
    let magic = ManuallyDrop::new(validate_magic_and_schema(
        found,
        MAGIC_JOURNAL_EVENT,
        version,
    ));
    if found != MAGIC_JOURNAL_EVENT {
        assert!(matches!(*magic, Err(JournalError::BadMagic { found: actual }) if actual == found));
    } else if version > CURRENT_SCHEMA_VERSION {
        assert!(
            matches!(*magic, Err(JournalError::UnsupportedSchemaVersion { version: actual }) if actual == version)
        );
    }

    if !matches!(kind, 1..=4 | 10..=51 | 54..=57) {
        let tag = ManuallyDrop::new(validate_known_kind(kind));
        assert!(
            matches!(*tag, Err(JournalError::UnknownRecordKind { kind: actual }) if actual == kind)
        );
    }

    let size: u32 = kani::any();
    let lengths = ManuallyDrop::new(validate_header_lengths(found, size, max));
    if found != RECORD_HEADER_LEN {
        assert!(
            matches!(*lengths, Err(JournalError::HeaderLengthMismatch { found: actual }) if actual == found)
        );
    } else if size > max {
        assert!(
            matches!(*lengths, Err(JournalError::PayloadTooLarge { len, max: limit }) if len == size && limit == max)
        );
    } else {
        assert!(lengths.is_ok());
    }
}
