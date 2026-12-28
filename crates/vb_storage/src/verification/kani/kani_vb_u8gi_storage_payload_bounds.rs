#![cfg(kani)]
#![forbid(unsafe_code)]

use crate::codec::header::validate_header_lengths;
use crate::constants::RECORD_HEADER_LEN;
use crate::error::JournalError;
use core::mem::ManuallyDrop;

// Check the entire decision, including simultaneous length violations.
#[kani::proof]
#[kani::unwind(1)]
pub fn vb_u8gi_storage_payload_bounds_arbitrary() {
    let header = kani::any();
    let size = kani::any();
    let limit = kani::any();
    let result = ManuallyDrop::new(validate_header_lengths(header, size, limit));
    match *result {
        Ok(()) => assert!(header == RECORD_HEADER_LEN && size <= limit),
        Err(JournalError::HeaderLengthMismatch { found }) => {
            assert!(header != RECORD_HEADER_LEN && header == found)
        }
        Err(JournalError::PayloadTooLarge { len, max }) => {
            assert!(header == RECORD_HEADER_LEN && size > limit && size == len && limit == max)
        }
        Err(_) => panic!("unexpected length error"),
    }
}
