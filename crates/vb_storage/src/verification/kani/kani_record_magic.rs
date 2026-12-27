#![forbid(unsafe_code)]

use crate::codec::header::decode_record_header;
use crate::constants::{CURRENT_SCHEMA_VERSION, MAGIC_WORKFLOW_SOURCE, RECORD_HEADER_BYTES};
use crate::error::JournalError;

fn check_magic(found: u32, expected: u32) {
    let mut bytes = [0; RECORD_HEADER_BYTES];
    bytes[..4].copy_from_slice(&found.to_le_bytes());
    // A future version witnesses successful magic validation without depending on the CRC.
    let version = CURRENT_SCHEMA_VERSION + 1;
    bytes[4..6].copy_from_slice(&version.to_le_bytes());
    let result = decode_record_header(&bytes, expected, u32::MAX);
    if found == expected {
        assert!(
            matches!(result, Err(JournalError::UnsupportedSchemaVersion {version: v}) if v == version)
        );
    } else {
        assert!(matches!(result, Err(JournalError::BadMagic {found: actual}) if actual == found));
    }
}

// Every input fails at the magic or schema check. Fixed-size field reads
// and these flat errors need no iteration or recursive error cleanup.
#[kani::proof]
#[kani::unwind(1)]
fn kani_record_magic_rejects_wrong_magic() {
    check_magic(kani::any(), kani::any());
}

#[kani::proof]
#[kani::unwind(1)]
fn kani_record_magic_accepts_correct_magic() {
    let expected = kani::any();
    check_magic(expected, expected);
}

#[kani::proof]
#[kani::unwind(1)]
fn kani_record_magic_rejects_zero() {
    check_magic(0, MAGIC_WORKFLOW_SOURCE);
}

#[kani::proof]
#[kani::unwind(1)]
fn kani_record_magic_rejects_all_ones() {
    check_magic(u32::MAX, MAGIC_WORKFLOW_SOURCE);
}
