#![cfg(kani)]
#![forbid(unsafe_code)]

use core::mem::ManuallyDrop;

use crate::{
    codec::header::{decode_with_checksum, record_header_bytes, validate_magic_and_schema},
    constants::{CURRENT_SCHEMA_VERSION, RECORD_HEADER_BYTES},
    error::JournalError,
};

const MAX_PAYLOAD_LEN: u32 = 1024;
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

// Quantify over the CRC result, including collisions. The native bit-flip
// regression and kani_record_crc separately exercise the actual CRC32C.
#[kani::proof]
#[kani::unwind(1)]
fn kani_arbitrary_header_60_bytes() {
    let header: [u8; RECORD_HEADER_BYTES] = kani::any();
    let calculated: u32 = kani::any();
    let checked = ManuallyDrop::new(decode_with_checksum(
        &header,
        EXPECTED_MAGIC,
        MAX_PAYLOAD_LEN,
        |prefix| {
            assert_eq!(prefix.len(), 56);
            calculated
        },
    ));
    let result = &*checked;
    match result {
        Ok(decoded) => {
            assert_eq!(decoded.magic, EXPECTED_MAGIC);
            assert_eq!(decoded.header_checksum, calculated);
            assert_eq!(decoded.schema_version, CURRENT_SCHEMA_VERSION);
            assert_eq!(decoded.header_len, crate::constants::RECORD_HEADER_LEN);
            assert!(decoded.payload_len <= MAX_PAYLOAD_LEN);
            assert!(matches!(decoded.record_kind, 10..=29 | 31..=39 | 41 | 43..=49 | 51 | 54..=57));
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

// Quantify over the CRC result, including collisions. The native bit-flip
// regression and kani_record_crc separately exercise the actual CRC32C.
#[kani::proof]
#[kani::unwind(1)]
fn kani_decode_header_exhaustive_error_coverage() {
    let header: [u8; RECORD_HEADER_BYTES] = kani::any();
    let length: usize = kani::any();
    let input = &header[..length.min(RECORD_HEADER_BYTES)];
    let calculated: u32 = kani::any();
    let checked = ManuallyDrop::new(decode_with_checksum(
        input,
        EXPECTED_MAGIC,
        MAX_PAYLOAD_LEN,
        |prefix| {
            assert_eq!(prefix.len(), 56);
            calculated
        },
    ));
    let result = &*checked;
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
