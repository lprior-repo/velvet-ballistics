#![forbid(unsafe_code)]

use crate::codec::header::validate_header_lengths;
use crate::constants::RECORD_HEADER_LEN;
use crate::error::JournalError;
use core::mem::ManuallyDrop;

// The production length gate precedes CRC. Its errors have scalar fields only.
fn check_length(len: u32, max: u32) {
    let result = ManuallyDrop::new(validate_header_lengths(RECORD_HEADER_LEN, len, max));
    if len <= max {
        assert!(result.is_ok());
    } else {
        assert!(
            matches!(*result, Err(JournalError::PayloadTooLarge { len: actual, max: limit }) if actual == len && limit == max)
        );
    }
}

#[kani::proof]
#[kani::unwind(1)]
fn kani_record_payload_len_within_max() {
    let len: u32 = kani::any();
    let max: u32 = kani::any();
    if len <= max {
        check_length(len, max);
    }
}

#[kani::proof]
#[kani::unwind(1)]
fn kani_record_payload_len_exceeds_max() {
    let len: u32 = kani::any();
    let max: u32 = kani::any();
    if len > max {
        check_length(len, max);
    }
}

#[kani::proof]
#[kani::unwind(1)]
fn kani_record_payload_len_exactly_over_max() {
    let max: u32 = kani::any();
    if let Some(len) = max.checked_add(1) {
        check_length(len, max);
    }
}

#[kani::proof]
#[kani::unwind(1)]
fn kani_record_payload_len_exactly_at_max() {
    let max = kani::any();
    check_length(max, max);
}

#[kani::proof]
#[kani::unwind(1)]
fn kani_record_payload_len_rejects_nonzero_when_max_zero() {
    check_length(kani::any(), 0);
}
