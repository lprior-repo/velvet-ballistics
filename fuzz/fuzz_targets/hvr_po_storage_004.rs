#![no_main]

//! Fuzz target: HVR-PO-STORAGE-004 — storage layer memory-safety invariants
//!
//! Oracle: no panics, no out-of-bounds reads on any input for all record kinds.
//! Decodes random byte sequences as every known record kind and asserts that
//! successful decodes produce valid events, while failures use typed errors.
//!
//! Run with: cargo run --bin hvr_po_storage_004 -- < corpus

use libfuzzer_sys::fuzz_target;
use vb_storage::JournalError;

fuzz_target!(|data: &[u8]| {
    if data.is_empty() {
        return;
    }

    // Decode as every known record kind — must not panic for any input.
    observe_decode(vb_storage::decode_journal_event(data, vb_storage::MAGIC_JOURNAL_EVENT, vb_storage::MAX_JOURNAL_EVENT_PAYLOAD_BYTES));
    observe_decode(vb_storage::decode_journal_event(data, vb_storage::MAGIC_BLOB, vb_storage::MAX_BLOB_BYTES));
    observe_decode(vb_storage::decode_journal_event(data, vb_storage::MAGIC_COMPILED_ARTIFACT, vb_storage::MAX_COMPILED_IR_BYTES));
    observe_decode(vb_storage::decode_journal_event(data, vb_storage::MAGIC_SNAPSHOT, vb_storage::MAX_SNAPSHOT_BYTES));
    observe_decode(vb_storage::decode_journal_event(data, vb_storage::MAGIC_WORKFLOW_SOURCE, vb_storage::MAX_WORKFLOW_SOURCE_BYTES));
    observe_decode(vb_storage::decode_journal_event(data, vb_storage::MAGIC_INDEX_RECORD, vb_storage::MAX_RUN_HEADER_BYTES));

    // Truncated payloads: cut the input in half and decode — must not panic.
    let split = data.len() / 2;
    observe_decode(vb_storage::decode_journal_event(&data[split..], vb_storage::MAGIC_JOURNAL_EVENT, vb_storage::MAX_JOURNAL_EVENT_PAYLOAD_BYTES));

    // Empty decode (edge case)
    observe_decode(vb_storage::decode_journal_event(&[], vb_storage::MAGIC_JOURNAL_EVENT, vb_storage::MAX_JOURNAL_EVENT_PAYLOAD_BYTES));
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
            ), "journal event decode must fail with a typed storage codec error");
        }
    }
}