#![cfg(kani)]
#![forbid(unsafe_code)]

use crate::{
    codec::decode_record_header,
    constants::{CRC_OFFSET, CURRENT_SCHEMA_VERSION, RECORD_HEADER_BYTES},
    error::JournalError,
};

const MAX_PAYLOAD_LEN: u32 = 1024;
const EXPECTED_MAGIC: u32 = 0x5642_4A45;

// Truncation, bad magic and incompatible schema all fail before the CRC.
// These paths only use fixed-size reads and return flat errors, so a single
// unwind suffices even though other JournalError variants own recursive data.
#[kani::proof]
#[kani::unwind(1)]
fn kani_truncated_header_zero_bytes() {
    let header: &[u8] = &[];
    let result = decode_record_header(header, EXPECTED_MAGIC, MAX_PAYLOAD_LEN);
    assert!(matches!(result, Err(JournalError::UnexpectedEof)));
}

#[kani::proof]
#[kani::unwind(1)]
fn kani_truncated_header_30_bytes() {
    let header: [u8; 30] = kani::any();
    let result = decode_record_header(&header, EXPECTED_MAGIC, MAX_PAYLOAD_LEN);
    assert!(matches!(result, Err(JournalError::UnexpectedEof)));
}

#[kani::proof]
#[kani::unwind(1)]
fn kani_truncated_header_59_bytes() {
    let header: [u8; 59] = kani::any();
    let result = decode_record_header(&header, EXPECTED_MAGIC, MAX_PAYLOAD_LEN);
    assert!(matches!(result, Err(JournalError::UnexpectedEof)));
}

#[kani::proof]
#[kani::unwind(1)]
fn kani_bad_magic_bytes() {
    let mut header: [u8; RECORD_HEADER_BYTES] = kani::any();
    header[0..4].copy_from_slice(&0xDEADBEEFu32.to_le_bytes());
    let result = decode_record_header(&header, EXPECTED_MAGIC, MAX_PAYLOAD_LEN);
    assert!(matches!(result, Err(JournalError::BadMagic { .. })));
}

#[kani::proof]
#[kani::unwind(1)]
fn kani_wrong_magic_any_value() {
    let mut header: [u8; RECORD_HEADER_BYTES] = kani::any();
    let wrong_magic: u32 = kani::any();
    if wrong_magic == EXPECTED_MAGIC {
        return;
    }
    header[0..4].copy_from_slice(&wrong_magic.to_le_bytes());
    header[4..6].copy_from_slice(&CURRENT_SCHEMA_VERSION.to_le_bytes());
    header[6..8].copy_from_slice(&10u16.to_le_bytes());
    header[8..12].copy_from_slice(&60u32.to_le_bytes());
    header[12..16].copy_from_slice(&0u32.to_le_bytes());
    let result = decode_record_header(&header, EXPECTED_MAGIC, MAX_PAYLOAD_LEN);
    assert!(matches!(result, Err(JournalError::BadMagic { .. })));
}

#[kani::proof]
#[kani::unwind(1)]
fn kani_future_schema_version() {
    let mut header: [u8; RECORD_HEADER_BYTES] = kani::any();
    header[0..4].copy_from_slice(&EXPECTED_MAGIC.to_le_bytes());
    let future_version = CURRENT_SCHEMA_VERSION.saturating_add(1);
    header[4..6].copy_from_slice(&future_version.to_le_bytes());
    header[6..8].copy_from_slice(&10u16.to_le_bytes());
    header[8..12].copy_from_slice(&60u32.to_le_bytes());
    header[12..16].copy_from_slice(&0u32.to_le_bytes());
    let result = decode_record_header(&header, EXPECTED_MAGIC, MAX_PAYLOAD_LEN);
    assert!(matches!(
        result,
        Err(JournalError::UnsupportedSchemaVersion { .. })
    ));
}

#[kani::proof]
#[kani::unwind(1)]
fn kani_past_schema_version() {
    let mut header: [u8; RECORD_HEADER_BYTES] = kani::any();
    header[0..4].copy_from_slice(&EXPECTED_MAGIC.to_le_bytes());
    let past_version: u16 = kani::any();
    if past_version >= CURRENT_SCHEMA_VERSION {
        return;
    }
    header[4..6].copy_from_slice(&past_version.to_le_bytes());
    header[6..8].copy_from_slice(&10u16.to_le_bytes());
    header[8..12].copy_from_slice(&60u32.to_le_bytes());
    header[12..16].copy_from_slice(&0u32.to_le_bytes());
    let result = decode_record_header(&header, EXPECTED_MAGIC, MAX_PAYLOAD_LEN);
    assert!(matches!(
        result,
        Err(JournalError::MigrationRequired { .. })
    ));
}

// Kani #2 cannot execute CPUID inline assembly. Advertise no optional
// features to exercise crc32c's real software path. SIMD is not covered.
#[cfg(target_arch = "x86_64")]
pub(crate) fn no_cpu_features(_: u32, _: u32) -> std::arch::x86_64::CpuidResult {
    std::arch::x86_64::CpuidResult {
        eax: 0,
        ebx: 0,
        ecx: 0,
        edx: 0,
    }
}

#[cfg(target_arch = "x86_64")]
const _: fn(u32, u32) -> std::arch::x86_64::CpuidResult = no_cpu_features;

// The 56-byte CRC input splits into at most seven leading bytes,
// seven aligned u64 words and seven trailing bytes. Each loop
// needs at most seven visits plus its exit check.
// Kani #2. Select software CRC32C without executing CPUID assembly.
#[kani::proof]
#[cfg_attr(
    target_arch = "x86_64",
    kani::stub(std::arch::x86_64::__cpuid_count, no_cpu_features)
)]
#[kani::unwind(8)]
fn kani_bad_crc() {
    let mut header: [u8; RECORD_HEADER_BYTES] = kani::any();
    header[0..4].copy_from_slice(&EXPECTED_MAGIC.to_le_bytes());
    header[4..6].copy_from_slice(&CURRENT_SCHEMA_VERSION.to_le_bytes());
    header[6..8].copy_from_slice(&10u16.to_le_bytes());
    header[8..12].copy_from_slice(&60u32.to_le_bytes());
    header[12..16].copy_from_slice(&0u32.to_le_bytes());
    let good_checksum = crc32c::crc32c(&header[..CRC_OFFSET]);
    let bad_checksum = good_checksum.wrapping_add(1);
    header[CRC_OFFSET..CRC_OFFSET.saturating_add(4)].copy_from_slice(&bad_checksum.to_le_bytes());
    let result = decode_record_header(&header, EXPECTED_MAGIC, MAX_PAYLOAD_LEN);
    assert!(matches!(result, Err(JournalError::HeaderChecksumMismatch)));
}

// Kani #2. Select software CRC32C without executing CPUID assembly.
#[kani::proof]
#[cfg_attr(
    target_arch = "x86_64",
    kani::stub(std::arch::x86_64::__cpuid_count, no_cpu_features)
)]
#[kani::unwind(8)]
fn kani_arbitrary_header_60_bytes() {
    let header: [u8; RECORD_HEADER_BYTES] = kani::any();
    let result = decode_record_header(&header, EXPECTED_MAGIC, MAX_PAYLOAD_LEN);
    match result {
        Ok(decoded) => {
            assert_eq!(decoded.magic, EXPECTED_MAGIC);
            assert_eq!(decoded.schema_version, CURRENT_SCHEMA_VERSION);
            assert_eq!(decoded.header_len, crate::constants::RECORD_HEADER_LEN);
            assert!(decoded.payload_len <= MAX_PAYLOAD_LEN);
            assert!(matches!(decoded.record_kind, 10..=29 | 31..=39 | 41 | 43..=49 | 51 | 54..=56));
            kani::cover!(true, "decode succeeded");
        }
        Err(JournalError::UnexpectedEof) => panic!("full header rejected as truncated"),
        Err(JournalError::BadMagic { .. }) => {}
        Err(JournalError::UnsupportedSchemaVersion { .. }) => {}
        Err(JournalError::MigrationRequired { .. }) => {}
        Err(JournalError::HeaderChecksumMismatch) => {}
        Err(_) => {}
    }
}

// Kani #2. Select software CRC32C without executing CPUID assembly.
#[kani::proof]
#[cfg_attr(
    target_arch = "x86_64",
    kani::stub(std::arch::x86_64::__cpuid_count, no_cpu_features)
)]
#[kani::unwind(8)]
fn kani_decode_header_exhaustive_error_coverage() {
    let header: [u8; RECORD_HEADER_BYTES] = kani::any();
    let length: usize = kani::any();
    let input = &header[..length.min(RECORD_HEADER_BYTES)];
    let result = decode_record_header(input, EXPECTED_MAGIC, MAX_PAYLOAD_LEN);
    assert_eq!(
        matches!(result, Err(JournalError::UnexpectedEof)),
        length < RECORD_HEADER_BYTES
    );
    kani::cover!(
        result.is_ok(),
        "decode_record_header returns Ok on arbitrary 60 bytes"
    );
    kani::cover!(
        matches!(result, Err(JournalError::UnexpectedEof)),
        "decode_record_header returns UnexpectedEof"
    );
    kani::cover!(
        matches!(result, Err(JournalError::BadMagic { .. })),
        "decode_record_header returns BadMagic"
    );
    kani::cover!(
        matches!(result, Err(JournalError::HeaderChecksumMismatch)),
        "decode_record_header returns HeaderChecksumMismatch"
    );
}
