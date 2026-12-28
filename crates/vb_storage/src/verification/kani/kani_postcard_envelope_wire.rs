#![forbid(unsafe_code)]
#![cfg(kani)]

use crate::codec::header::{
    decode_with_checksum, validate_header_fields, validate_header_lengths,
    validate_magic_and_schema,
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
fn kani_harness_bad_magic_no_allocation() {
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
fn kani_harness_payload_len_bounds() {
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
fn kani_harness_storage_decode_order() {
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
fn kani_harness_crc_before_digest() {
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
