#![cfg(kani)]
#![forbid(unsafe_code)]

use core::mem::ManuallyDrop;

use crate::{
    codec::{
        header::decode_record_header_unchecked_len,
        header::{record_header_bytes, validate_magic_and_schema},
    },
    constants::{CURRENT_SCHEMA_VERSION, RECORD_HEADER_BYTES},
    error::JournalError,
};

const EXPECTED_MAGIC: u32 = 0x5642_4A45;

// Truncation, bad magic and incompatible schema all fail before the CRC.
// These paths only use fixed-size reads and return flat errors, so a single
// unwind suffices. Only scalar errors are possible here. Do not pull the
// recursive drop glue of unrelated errors into the verification condition.
#[kani::proof]
#[kani::unwind(1)]
fn kani_truncated_header_zero_bytes() {
    let header: &[u8] = &[];
    let result = ManuallyDrop::new(record_header_bytes(header));
    assert!(matches!(*result, Err(JournalError::UnexpectedEof)));
}

#[kani::proof]
#[kani::unwind(1)]
fn kani_truncated_header_30_bytes() {
    let header: [u8; 30] = kani::any();
    let result = ManuallyDrop::new(record_header_bytes(&header));
    assert!(matches!(*result, Err(JournalError::UnexpectedEof)));
}

#[kani::proof]
#[kani::unwind(1)]
fn kani_truncated_header_59_bytes() {
    let header: [u8; 59] = kani::any();
    let result = ManuallyDrop::new(record_header_bytes(&header));
    assert!(matches!(*result, Err(JournalError::UnexpectedEof)));
}

#[kani::proof]
#[kani::unwind(1)]
fn kani_bad_magic_bytes() {
    let found = u32::from_le_bytes([0xef, 0xbe, 0xad, 0xde]);
    let result = ManuallyDrop::new(validate_magic_and_schema(
        found,
        EXPECTED_MAGIC,
        kani::any(),
    ));
    assert!(matches!(
        *result,
        Err(JournalError::BadMagic { found: 0xDEADBEEF })
    ));
}

#[kani::proof]
#[kani::unwind(1)]
fn kani_wrong_magic_any_value() {
    let found: u32 = kani::any();
    if found != EXPECTED_MAGIC {
        let result = ManuallyDrop::new(validate_magic_and_schema(
            found,
            EXPECTED_MAGIC,
            CURRENT_SCHEMA_VERSION,
        ));
        assert!(
            matches!(*result, Err(JournalError::BadMagic { found: actual }) if actual == found)
        );
    }
}

#[kani::proof]
#[kani::unwind(1)]
fn kani_future_schema_version() {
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
#[kani::unwind(1)]
fn kani_past_schema_version() {
    let version: u16 = kani::any();
    if version < CURRENT_SCHEMA_VERSION {
        let result = core::mem::ManuallyDrop::new(
            crate::codec::validation::validate_schema_version(version),
        );
        assert!(matches!(
            &*result,
            Err(JournalError::MigrationRequired { from, to: CURRENT_SCHEMA_VERSION })
                if *from == version
        ));
    }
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

// All calculated and stored CRC pairs, including wraparound. The separate
// kani_record_crc proofs use real CRC32C on populated and damaged headers.
#[kani::proof]
fn kani_bad_crc() {
    let calculated: u32 = kani::any();
    let stored: u32 = kani::any();
    let result = ManuallyDrop::new(crate::codec::header::validate_header_checksum(
        calculated, stored,
    ));
    if calculated == stored {
        assert!(result.is_ok());
    } else {
        assert!(matches!(*result, Err(JournalError::HeaderChecksumMismatch)));
    }
    kani::cover!(calculated == u32::MAX && stored == 0, "wrapping corruption");
    kani::cover!(calculated == stored, "matching checksum");
}

// Check every field and byte of the actual parser. Semantic admission and
// CRC are separate, so every one of the 2^480 inputs reaches these checks.
#[kani::proof]
#[kani::unwind(1)]
fn kani_arbitrary_header_60_bytes() {
    let bytes: [u8; RECORD_HEADER_BYTES] = kani::any();
    let decoded = ManuallyDrop::new(decode_record_header_unchecked_len(&bytes));
    let Ok(h) = &*decoded else {
        panic!("full header rejected as truncated");
    };
    let i = kani::any::<usize>() % 32;
    assert_eq!(h.magic.to_le_bytes()[i % 4], bytes[i % 4]);
    assert_eq!(h.schema_version.to_le_bytes()[i % 2], bytes[4 + i % 2]);
    assert_eq!(h.record_kind.to_le_bytes()[i % 2], bytes[6 + i % 2]);
    assert_eq!(h.header_len.to_le_bytes()[i % 4], bytes[8 + i % 4]);
    assert_eq!(h.payload_len.to_le_bytes()[i % 4], bytes[12 + i % 4]);
    assert_eq!(h.sequence.to_le_bytes()[i % 8], bytes[16 + i % 8]);
    assert_eq!(h.payload_digest[i], bytes[24 + i]);
    assert_eq!(h.header_checksum.to_le_bytes()[i % 4], bytes[56 + i % 4]);
}

// Every short length and full length, with and without remainder bytes.
#[kani::proof]
#[kani::unwind(1)]
fn kani_decode_header_exhaustive_error_coverage() {
    let bytes: [u8; 64] = kani::any();
    let length = kani::any::<usize>() % 65;
    let checked = ManuallyDrop::new(record_header_bytes(&bytes[..length]));
    if length < 60 {
        assert!(matches!(*checked, Err(JournalError::UnexpectedEof)));
    } else {
        let i = kani::any::<usize>() % 60;
        assert!(matches!(*checked,Ok(header) if header.len()==60 && header[i]==bytes[i]));
    }
    kani::cover!(length == 59, "one byte short");
    kani::cover!(length == 60, "exactly a header");
    kani::cover!(length > 60, "payload excluded");
}
