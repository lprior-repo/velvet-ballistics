#![forbid(unsafe_code)]

use crate::codec::header::decode_record_header;
use crate::constants::{
    CURRENT_SCHEMA_VERSION, MAGIC_WORKFLOW_SOURCE, RECORD_HEADER_BYTES, RECORD_HEADER_LEN,
};
use crate::error::JournalError;

fn check_length(len: u32, max: u32) {
    let mut header = [0; RECORD_HEADER_BYTES];
    header[..4].copy_from_slice(&MAGIC_WORKFLOW_SOURCE.to_le_bytes());
    header[4..6].copy_from_slice(&CURRENT_SCHEMA_VERSION.to_le_bytes());
    header[6..8].copy_from_slice(&crate::RecordKind::WorkflowSource.id().to_le_bytes());
    header[8..12].copy_from_slice(&RECORD_HEADER_LEN.to_le_bytes());
    header[12..16].copy_from_slice(&len.to_le_bytes());

    let result = decode_record_header(&header, MAGIC_WORKFLOW_SOURCE, max);
    if len <= max {
        // The unsealed header can only fail the checksum after passing the length gate.
        match result {
            Ok(decoded) => assert_eq!(decoded.payload_len, len),
            Err(JournalError::HeaderChecksumMismatch) => {}
            Err(_) => panic!("valid payload length rejected before checksum"),
        }
    } else {
        assert!(matches!(
            result,
            Err(JournalError::PayloadTooLarge { len: actual, max: limit })
                if actual == len && limit == max
        ));
    }
}

// The 56-byte CRC input splits into at most seven leading bytes,
// seven aligned u64 words and seven trailing bytes. Each loop
// needs at most seven visits plus its exit check.
// Kani #2. Select software CRC32C without executing CPUID assembly.
#[kani::proof]
#[cfg_attr(
    target_arch = "x86_64",
    kani::stub(std::arch::x86_64::__cpuid_count, crate::kani_codec::no_cpu_features)
)]
#[kani::unwind(8)]
fn kani_record_payload_len_within_max() {
    let len: u32 = kani::any();
    let max: u32 = kani::any();
    if len <= max {
        check_length(len, max);
    }
}

// Over-limit inputs fail immediately after fixed-size field reads, before
// CRC traversal. PayloadTooLarge contains only the two scalar lengths.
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

// Kani #2. Select software CRC32C without executing CPUID assembly.
#[kani::proof]
#[cfg_attr(
    target_arch = "x86_64",
    kani::stub(std::arch::x86_64::__cpuid_count, crate::kani_codec::no_cpu_features)
)]
#[kani::unwind(8)]
fn kani_record_payload_len_exactly_at_max() {
    let max = kani::any();
    check_length(max, max);
}

// Kani #2. Select software CRC32C without executing CPUID assembly.
#[kani::proof]
#[cfg_attr(
    target_arch = "x86_64",
    kani::stub(std::arch::x86_64::__cpuid_count, crate::kani_codec::no_cpu_features)
)]
#[kani::unwind(8)]
fn kani_record_payload_len_rejects_nonzero_when_max_zero() {
    check_length(kani::any(), 0);
}
