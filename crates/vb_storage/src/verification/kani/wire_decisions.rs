#![forbid(unsafe_code)]
#![cfg(kani)]

use crate::codec::header::{
    decode_record_header_unchecked_len, decode_with_checksum, record_header_bytes,
    validate_header_fields, validate_header_lengths, validate_magic_and_schema,
};
use crate::constants::{
    CRC_OFFSET, CURRENT_SCHEMA_VERSION, MAGIC_JOURNAL_EVENT, MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
    RECORD_HEADER_BYTES, RECORD_HEADER_LEN,
};
use crate::{JournalError, RecordKind};
use core::mem::ManuallyDrop;

fn journal_header(payload_len: u32) -> [u8; RECORD_HEADER_BYTES] {
    let mut header: [u8; RECORD_HEADER_BYTES] = kani::any();
    header[..4].copy_from_slice(&MAGIC_JOURNAL_EVENT.to_le_bytes());
    header[4..6].copy_from_slice(&CURRENT_SCHEMA_VERSION.to_le_bytes());
    header[6..8].copy_from_slice(&RecordKind::RunAccepted.id().to_le_bytes());
    header[8..12].copy_from_slice(&RECORD_HEADER_LEN.to_le_bytes());
    header[12..16].copy_from_slice(&payload_len.to_le_bytes());
    header
}

// Bad magic and oversized length both return flat errors before CRC or payload processing.
#[kani::proof]
#[kani::unwind(1)]
fn wire_magic_precedence() {
    let expected = kani::any();
    let magic = kani::any();
    if magic != expected {
        let result = ManuallyDrop::new(validate_magic_and_schema(magic, expected, kani::any()));
        assert!(matches!(*result, Err(JournalError::BadMagic { found }) if found == magic));
        kani::cover!(
            matches!(*result, Err(JournalError::BadMagic { .. })),
            "BadMagic path"
        );
    }
}

#[kani::proof]
#[kani::unwind(1)]
fn wire_length_bounds() {
    let size = kani::any();
    let limit = kani::any();
    if size > limit {
        let result = ManuallyDrop::new(validate_header_lengths(RECORD_HEADER_LEN, size, limit));
        assert!(
            matches!(*result, Err(JournalError::PayloadTooLarge {len,max}) if len == size && max == limit)
        );
        kani::cover!(
            matches!(*result, Err(JournalError::PayloadTooLarge { .. })),
            "PayloadTooLarge path"
        );
    }
}

// The structural gate is shared with decode_record_header. The next proof
// checks the CRC stage and the native caller checks both stages together.
#[kani::proof]
#[kani::unwind(1)]
fn wire_storage_order() {
    let magic: u32 = kani::any();
    let size: u32 = kani::any();
    let limit: u32 = kani::any();
    let header = crate::types::RecordHeader {
        magic,
        schema_version: CURRENT_SCHEMA_VERSION,
        record_kind: RecordKind::RunAccepted.id(),
        header_len: RECORD_HEADER_LEN,
        payload_len: size,
        sequence: kani::any(),
        payload_digest: kani::any(),
        header_checksum: kani::any(),
    };
    let checked = ManuallyDrop::new(validate_header_fields(&header, MAGIC_JOURNAL_EVENT, limit));
    if magic != MAGIC_JOURNAL_EVENT {
        assert!(matches!(*checked, Err(JournalError::BadMagic { found }) if found == magic));
    } else if size > limit {
        assert!(
            matches!(*checked, Err(JournalError::PayloadTooLarge {len,max}) if len == size && max == limit)
        );
    } else {
        assert!(checked.is_ok());
    }
    kani::cover!(
        size > limit && magic != MAGIC_JOURNAL_EVENT,
        "magic takes precedence over oversize"
    );
    kani::cover!(
        matches!(*checked, Err(JournalError::PayloadTooLarge { .. })),
        "payload limit"
    );
    kani::cover!(
        checked.is_ok() && size == limit,
        "exact fit proceeds to CRC"
    );
}

// Quantify over the CRC result, including collisions. The native bit-flip
// regression and kani_record_crc separately exercise the actual CRC32C.
#[kani::proof]
#[kani::unwind(1)]
fn wire_checksum_precedes_digest() {
    let mut header = journal_header(0);
    let calculated: u32 = kani::any();
    let bad_crc = calculated ^ 1;
    header[CRC_OFFSET..].copy_from_slice(&bad_crc.to_le_bytes());
    let checked = ManuallyDrop::new(decode_with_checksum(
        &header,
        MAGIC_JOURNAL_EVENT,
        MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
        |prefix| {
            assert_eq!(prefix.len(), 56);
            calculated
        },
    ));
    let result = &*checked;
    assert!(matches!(result, Err(JournalError::HeaderChecksumMismatch)));
    kani::cover!(
        matches!(result, Err(JournalError::HeaderChecksumMismatch)),
        "CRC error path"
    );
}

// All calculated and stored CRC pairs, including wraparound. The separate
// kani_record_crc proofs use real CRC32C on populated and damaged headers.
#[kani::proof]
fn wire_checksum_pairs() {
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
fn wire_all_parsed_bytes() {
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
fn wire_every_header_cut() {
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

// Prove the values carried by each production error, independently of CRC and
// wire decoding. These gates return only scalar errors, never owned data.
#[kani::proof]
#[kani::unwind(2)]
fn wire_numeric_error_fields() {
    let found: u32 = kani::any();
    let version: u16 = kani::any();
    let kind: u16 = kani::any();
    let max: u32 = kani::any();
    let magic = ManuallyDrop::new(validate_magic_and_schema(
        found,
        MAGIC_JOURNAL_EVENT,
        version,
    ));
    if found != MAGIC_JOURNAL_EVENT {
        assert!(matches!(*magic, Err(JournalError::BadMagic { found: actual }) if actual == found));
    } else if version > CURRENT_SCHEMA_VERSION {
        assert!(
            matches!(*magic, Err(JournalError::UnsupportedSchemaVersion { version: actual }) if actual == version)
        );
    }

    if !matches!(kind, 1..=4 | 10..=51 | 54..=57) {
        let tag = ManuallyDrop::new(crate::codec::validation::validate_known_kind(kind));
        assert!(
            matches!(*tag, Err(JournalError::UnknownRecordKind { kind: actual }) if actual == kind)
        );
    }

    let size: u32 = kani::any();
    let lengths = ManuallyDrop::new(validate_header_lengths(found, size, max));
    if found != RECORD_HEADER_LEN {
        assert!(
            matches!(*lengths, Err(JournalError::HeaderLengthMismatch { found: actual }) if actual == found)
        );
    } else if size > max {
        assert!(
            matches!(*lengths, Err(JournalError::PayloadTooLarge { len, max: limit }) if len == size && limit == max)
        );
    } else {
        assert!(lengths.is_ok());
    }
}
