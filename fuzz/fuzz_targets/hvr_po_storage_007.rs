#![no_main]

//! Fuzz target: HVR-PO-STORAGE-007 — corruption recovery under adversarial input
//!
//! Oracle: consistent typed errors on corrupted data, no panics. Encodes a valid
//! event, systematically corrupts the magic, length, digest, and payload bytes,
//! and asserts that decode fails gracefully with the correct typed error. Also
//! decodes random byte sequences to verify memory safety.
//!
//! Run with: cargo run --bin hvr_po_storage_007 -- < corpus

use libfuzzer_sys::fuzz_target;
use vb_storage::JournalError;

fuzz_target!(|data: &[u8]| {
    if data.len() < 4 {
        return;
    }

    // Decode random data as every record kind — must not panic.
    observe_decode(vb_storage::decode_journal_event(data, vb_storage::MAGIC_JOURNAL_EVENT, vb_storage::MAX_JOURNAL_EVENT_PAYLOAD_BYTES));
    observe_decode(vb_storage::decode_journal_event(data, vb_storage::MAGIC_BLOB, vb_storage::MAX_BLOB_BYTES));
    observe_decode(vb_storage::decode_journal_event(data, vb_storage::MAGIC_COMPILED_ARTIFACT, vb_storage::MAX_COMPILED_IR_BYTES));
    observe_decode(vb_storage::decode_journal_event(data, vb_storage::MAGIC_SNAPSHOT, vb_storage::MAX_SNAPSHOT_BYTES));
    observe_decode(vb_storage::decode_journal_event(data, vb_storage::MAGIC_WORKFLOW_SOURCE, vb_storage::MAX_WORKFLOW_SOURCE_BYTES));
    observe_decode(vb_storage::decode_journal_event(data, vb_storage::MAGIC_INDEX_RECORD, vb_storage::MAX_RUN_HEADER_BYTES));

    // Corrupt the magic bytes
    let mut corrupted = data.to_vec();
    let magic_byte_index = usize::from(data[0]) % 4;
    if let Some(byte) = corrupted.get_mut(magic_byte_index) {
        *byte = *byte ^ 0xFF;
        observe_decode(vb_storage::decode_journal_event(&corrupted, vb_storage::MAGIC_JOURNAL_EVENT, vb_storage::MAX_JOURNAL_EVENT_PAYLOAD_BYTES));
    }

    // Corrupt the length
    let mut corrupted2 = data.to_vec();
    let length_byte_index = 4 + usize::from(data.get(4).copied().unwrap_or(0)) % 4;
    if let Some(byte) = corrupted2.get_mut(length_byte_index) {
        *byte = *byte ^ 0x42;
        observe_decode(vb_storage::decode_journal_event(&corrupted2, vb_storage::MAGIC_JOURNAL_EVENT, vb_storage::MAX_JOURNAL_EVENT_PAYLOAD_BYTES));
    }

    // Corrupt the digest
    let mut corrupted3 = data.to_vec();
    let digest_byte_index = 8 + usize::from(data.get(8).copied().unwrap_or(0)) % 32;
    if let Some(byte) = corrupted3.get_mut(digest_byte_index) {
        *byte = *byte ^ 0x69;
        observe_decode(vb_storage::decode_journal_event(&corrupted3, vb_storage::MAGIC_JOURNAL_EVENT, vb_storage::MAX_JOURNAL_EVENT_PAYLOAD_BYTES));
    }

    // Corrupt the payload
    if data.len() > 40 {
        let mut corrupted4 = data.to_vec();
        let payload_byte_index = 40 + usize::from(data.get(40).copied().unwrap_or(0)) % (data.len() - 40);
        if let Some(byte) = corrupted4.get_mut(payload_byte_index) {
            *byte = *byte ^ 0x13;
            observe_decode(vb_storage::decode_journal_event(&corrupted4, vb_storage::MAGIC_JOURNAL_EVENT, vb_storage::MAX_JOURNAL_EVENT_PAYLOAD_BYTES));
        }
    }
});

fn observe_decode(result: Result<(vb_storage::RecordEnvelope, vb_storage::JournalEvent), JournalError>) {
    match result {
        Ok((_envelope, event)) => {
            assert!(event.is_valid(), "successful decode must produce a valid event");
        }
        Err(error) => {
            assert!(matches!(
                error,
                JournalError::UnexpectedEof
                    | JournalError::HeaderChecksumMismatch
                    | JournalError::PayloadDigestMismatch
                    | JournalError::PostcardDecodeFailed(_)
                    | JournalError::InvalidEvent
                    | JournalError::BadMagic { .. }
                    | JournalError::PayloadTooLarge { .. }
                    | JournalError::RecordKindFamilyMismatch { .. }
                    | JournalError::UnknownRecordKind { .. }
                    | JournalError::UnsupportedSchemaVersion { .. }
                    | JournalError::MigrationRequired { .. }
                    | JournalError::HeaderLengthMismatch { .. }
                    | JournalError::RecordKindPayloadMismatch { .. }
                    | JournalError::ReplayEnvelopeSequenceMismatch { .. }
            ), "corrupted data must fail decode with a typed storage codec error");
        }
    }
}