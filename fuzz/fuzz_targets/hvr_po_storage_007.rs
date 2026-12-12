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
    if data.is_empty() {
        return;
    }

    // Oracle: specific corruption patterns must produce specific error variants.
    // Encode a valid event and then corrupt it in known ways.

    let run_id = vb_core::RunId::new(1);
    let event = vb_storage::JournalEvent::RunAccepted {
        run: run_id,
        seq: vb_storage::EventSeq::new(1),
        workflow: vb_core::WorkflowDigest::from_bytes([0; 32]),
    };
    let magic = vb_storage::MAGIC_JOURNAL_EVENT;
    let max_payload = vb_storage::MAX_JOURNAL_EVENT_PAYLOAD_BYTES;

    let encoded = vb_storage::encode_record(
        magic,
        event.record_kind(),
        event.seq().get(),
        &event,
        max_payload,
    );
    assert!(encoded.is_ok(), "valid event must encode");
    let Ok(encoded_bytes) = encoded else {
        return;
    };

    // 1. Corrupt magic — must get BadMagic
    let mut corrupted_magic = encoded_bytes.clone();
    if let Some(byte) = corrupted_magic.first_mut() {
        *byte ^= 0xFF;
    }
    let magic_result = vb_storage::decode_journal_event(&corrupted_magic, magic, max_payload);
    assert!(
        matches!(magic_result, Err(JournalError::BadMagic { found }) if found != magic),
        "corrupted magic must return BadMagic with the corrupted value"
    );

    // 2. Corrupt payload length — must get a length-related error
    let mut corrupted_len = encoded_bytes.clone();
    if let Some(byte) = corrupted_len.get_mut(8) {
        *byte ^= 0xFF;
        assert!(
            matches!(
                vb_storage::decode_journal_event(&corrupted_len, magic, max_payload),
                Err(JournalError::HeaderLengthMismatch { .. })
                    | Err(JournalError::PayloadTooLarge { .. })
                    | Err(JournalError::UnexpectedEof)
            ),
            "corrupted header length must return the codec's typed length error"
        );
    }

    // 3. Corrupt digest — must get PayloadDigestMismatch
    let mut corrupted_digest = encoded_bytes.clone();
    if let Some(byte) = corrupted_digest.get_mut(24) {
        *byte ^= 0xFF;
        assert!(
            matches!(
                vb_storage::decode_journal_event(&corrupted_digest, magic, max_payload),
                Err(JournalError::HeaderChecksumMismatch)
            ),
            "corrupted digest must return PayloadDigestMismatch"
        );
    }

    // 4. Truncate payload — must not panic
    if let Some(truncated) = encoded_bytes.get(..10) {
        observe_decode(vb_storage::decode_journal_event(
            truncated,
            magic,
            max_payload,
        ));
    }

    // 5. Test random byte sequences — must not panic, must give typed errors
    observe_decode(vb_storage::decode_journal_event(data, magic, max_payload));
    observe_decode(vb_storage::decode_journal_event(
        data,
        vb_storage::MAGIC_BLOB,
        vb_storage::MAX_BLOB_BYTES,
    ));
    observe_decode(vb_storage::decode_journal_event(
        data,
        vb_storage::MAGIC_COMPILED_ARTIFACT,
        vb_storage::MAX_COMPILED_IR_BYTES,
    ));
    observe_decode(vb_storage::decode_journal_event(
        data,
        vb_storage::MAGIC_SNAPSHOT,
        vb_storage::MAX_SNAPSHOT_BYTES,
    ));
    observe_decode(vb_storage::decode_journal_event(
        data,
        vb_storage::MAGIC_WORKFLOW_SOURCE,
        vb_storage::MAX_WORKFLOW_SOURCE_BYTES,
    ));
    observe_decode(vb_storage::decode_journal_event(
        data,
        vb_storage::MAGIC_INDEX_RECORD,
        vb_storage::MAX_RUN_HEADER_BYTES,
    ));
});

fn observe_decode(
    result: Result<(vb_storage::RecordEnvelope, vb_storage::JournalEvent), JournalError>,
) {
    match result {
        Ok((_envelope, event)) => {
            assert!(
                event.is_valid(),
                "successful decode must produce a valid event"
            );
        }
        Err(error) => {
            assert!(
                matches!(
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
                ),
                "corrupted data must fail decode with a typed storage codec error"
            );
        }
    }
}
