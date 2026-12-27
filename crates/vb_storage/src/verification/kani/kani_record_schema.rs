#![forbid(unsafe_code)]

use crate::codec::validation::validate_schema_version;
use crate::constants::CURRENT_SCHEMA_VERSION;
use crate::error::JournalError;

// These checks inspect only scalar or borrowed fields. The codec cannot
// return an owning error here, so skip drop glue for unrelated errors.
use core::mem::ManuallyDrop;

#[kani::proof]
fn kani_record_schema_accepts_current_version() {
    assert!((*ManuallyDrop::new(validate_schema_version(CURRENT_SCHEMA_VERSION))).is_ok());
}

#[kani::proof]
fn kani_record_schema_rejects_future_version() {
    let version: u16 = kani::any();
    if version > CURRENT_SCHEMA_VERSION {
        assert!(matches!(
            (*ManuallyDrop::new(validate_schema_version(version))),
            Err(JournalError::UnsupportedSchemaVersion { version: actual }) if actual == version
        ));
    }
}

#[kani::proof]
fn kani_record_schema_rejects_old_version() {
    let version: u16 = kani::any();
    if version < CURRENT_SCHEMA_VERSION {
        assert!(matches!(
            (*ManuallyDrop::new(validate_schema_version(version))),
            Err(JournalError::MigrationRequired { from, to: CURRENT_SCHEMA_VERSION }) if from == version
        ));
    }
}

#[kani::proof]
fn kani_record_schema_zero_returns_migration_required() {
    assert!(matches!(
        (*ManuallyDrop::new(validate_schema_version(0))),
        Err(JournalError::MigrationRequired {
            from: 0,
            to: CURRENT_SCHEMA_VERSION
        })
    ));
}
