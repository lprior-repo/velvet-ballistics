#![forbid(unsafe_code)]

use crate::codec::header::validate_magic_and_schema;
use crate::constants::{CURRENT_SCHEMA_VERSION, MAGIC_WORKFLOW_SOURCE};
use crate::error::JournalError;
use core::mem::ManuallyDrop;

fn check_magic(found: u32, expected: u32) {
    // A future version witnesses successful magic validation before schema refusal.
    let version = CURRENT_SCHEMA_VERSION + 1;
    let result = ManuallyDrop::new(validate_magic_and_schema(found, expected, version));
    if found == expected {
        assert!(
            matches!(*result, Err(JournalError::UnsupportedSchemaVersion {version: v}) if v == version)
        );
    } else {
        assert!(matches!(*result, Err(JournalError::BadMagic {found: actual}) if actual == found));
    }
}

// Every input fails at the magic or schema check. The scalar inputs
// and flat errors need no iteration or recursive error cleanup.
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
