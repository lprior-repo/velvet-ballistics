#![forbid(unsafe_code)]

use crate::codec::header::validate_header_checksum;
use crate::constants::{
    CRC_OFFSET, CURRENT_SCHEMA_VERSION, MAGIC_WORKFLOW_SOURCE, RECORD_HEADER_BYTES,
    RECORD_HEADER_LEN,
};
use crate::error::JournalError;
use core::mem::ManuallyDrop;

fn sealed_header(fill: u8) -> [u8; RECORD_HEADER_BYTES] {
    let mut bytes = [fill; RECORD_HEADER_BYTES];
    // Keep the routing fields valid so the decoder actually reaches CRC verification.
    bytes[..4].copy_from_slice(&MAGIC_WORKFLOW_SOURCE.to_le_bytes());
    bytes[4..6].copy_from_slice(&CURRENT_SCHEMA_VERSION.to_le_bytes());
    bytes[6..8].copy_from_slice(&crate::RecordKind::WorkflowSource.id().to_le_bytes());
    bytes[8..12].copy_from_slice(&RECORD_HEADER_LEN.to_le_bytes());
    let checksum = crc32c::crc32c(&bytes[..CRC_OFFSET]);
    bytes[CRC_OFFSET..].copy_from_slice(&checksum.to_le_bytes());
    bytes
}

// Check the real software checksum and production comparison, without
// traversing unrelated kind/length validation or recursive error drop glue.
fn check_crc(bytes: &[u8; RECORD_HEADER_BYTES]) -> ManuallyDrop<Result<(), JournalError>> {
    let stored = u32::from_le_bytes([bytes[56], bytes[57], bytes[58], bytes[59]]);
    ManuallyDrop::new(validate_header_checksum(
        crc32c::crc32c(&bytes[..CRC_OFFSET]),
        stored,
    ))
}

fn assert_mismatch(bytes: &[u8; RECORD_HEADER_BYTES]) {
    assert!(matches!(
        *check_crc(bytes),
        Err(JournalError::HeaderChecksumMismatch)
    ));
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
fn kani_record_crc_accepts_matching() {
    let bytes = sealed_header(0);
    assert!(check_crc(&bytes).is_ok());
}

// Kani #2. Select software CRC32C without executing CPUID assembly.
#[kani::proof]
#[cfg_attr(
    target_arch = "x86_64",
    kani::stub(std::arch::x86_64::__cpuid_count, crate::kani_codec::no_cpu_features)
)]
#[kani::unwind(8)]
fn kani_record_crc_rejects_mismatch() {
    let mut bytes = sealed_header(0);
    let incorrect: [u8; 4] = kani::any();
    if bytes[CRC_OFFSET..] != incorrect {
        bytes[CRC_OFFSET..].copy_from_slice(&incorrect);
        assert_mismatch(&bytes);
    }
}

// Kani #2. Select software CRC32C without executing CPUID assembly.
#[kani::proof]
#[cfg_attr(
    target_arch = "x86_64",
    kani::stub(std::arch::x86_64::__cpuid_count, crate::kani_codec::no_cpu_features)
)]
#[kani::unwind(8)]
fn kani_record_crc_rejects_zero() {
    let mut bytes = sealed_header(0);
    assert_ne!(bytes[CRC_OFFSET..], [0; 4]);
    bytes[CRC_OFFSET..].copy_from_slice(&[0; 4]);
    assert_mismatch(&bytes);
}

// Kani #2. Select software CRC32C without executing CPUID assembly.
#[kani::proof]
#[cfg_attr(
    target_arch = "x86_64",
    kani::stub(std::arch::x86_64::__cpuid_count, crate::kani_codec::no_cpu_features)
)]
#[kani::unwind(8)]
fn kani_record_crc_all_ones_header() {
    let bytes = sealed_header(0xff);
    assert!(check_crc(&bytes).is_ok());
}

// Kani #2. Select software CRC32C without executing CPUID assembly.
#[kani::proof]
#[cfg_attr(
    target_arch = "x86_64",
    kani::stub(std::arch::x86_64::__cpuid_count, crate::kani_codec::no_cpu_features)
)]
#[kani::unwind(8)]
fn kani_record_crc_detects_single_bit_flip() {
    let mut bytes = sealed_header(0);
    // Perturb the sequence or digest, where no earlier field validation can mask a CRC fault.
    let bit: usize = kani::any();
    if bit < (CRC_OFFSET - 16) * 8 {
        bytes[16 + bit / 8] ^= 1 << (bit % 8);
        assert_mismatch(&bytes);
    }
}
