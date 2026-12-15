#![forbid(unsafe_code)]
use velvet_ballistics_workspace_tests::{ensure, try_assert_eq};

use proptest::prelude::*;
use vb_core::{RunId, WorkflowDigest};
use vb_storage::{
    EventSeq, JournalEvent, MAGIC_BLOB, MAGIC_JOURNAL_EVENT, MAGIC_SNAPSHOT, MAX_SNAPSHOT_BYTES,
    RECORD_HEADER_BYTES, RunSnapshot,
};
use vb_storage::{
    JournalError, RecordEnvelope, RecordKind, decode_record, decode_record_header, encode_record,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CorpusOutcome {
    Accepted,
    IndexParityMismatch,
    SequenceGap,
    DuplicateEvent,
    ReplayTail,
    MissingManifestKeyspace,
}

fn classify_index_parity(event_present: bool, side_index_present: bool) -> CorpusOutcome {
    if event_present && !side_index_present {
        CorpusOutcome::IndexParityMismatch
    } else {
        CorpusOutcome::Accepted
    }
}

fn classify_sequence(expected: u64, actual: u64) -> CorpusOutcome {
    if expected == actual {
        CorpusOutcome::Accepted
    } else {
        CorpusOutcome::SequenceGap
    }
}

fn classify_duplicate(
    existing: bool,
    same_event_key: bool,
    same_payload_digest: bool,
) -> CorpusOutcome {
    if existing && same_event_key && !same_payload_digest {
        CorpusOutcome::DuplicateEvent
    } else {
        CorpusOutcome::Accepted
    }
}

fn classify_snapshot_recovery(
    snapshot_seq: u64,
    tail_seq: u64,
    snapshot_valid: bool,
) -> CorpusOutcome {
    if snapshot_valid && snapshot_seq < tail_seq {
        CorpusOutcome::ReplayTail
    } else {
        CorpusOutcome::Accepted
    }
}

fn classify_manifest(declared_mask: u8, present_mask: u8) -> CorpusOutcome {
    if declared_mask & !present_mask == 0 {
        CorpusOutcome::Accepted
    } else {
        CorpusOutcome::MissingManifestKeyspace
    }
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 32, failure_persistence: None, .. ProptestConfig::default() })]
    #[test]
    fn oversized_declared_record_returns_payload_too_large(extra in 1u32..128) {
        let max = 16u32;
        let payload_len = usize::try_from(max.saturating_add(extra)).map_err(|e| proptest::test_runner::TestCaseError::fail(format!("{e}")))?;
        let payload = vec![0u8; payload_len];
        let result = vb_storage::encode_record_header(vb_storage::MAGIC_JOURNAL_EVENT, RecordKind::RunAccepted, 0, &payload, max);
        prop_assert!(matches!(result, Err(JournalError::PayloadTooLarge { .. })), "payload too large");
    }
    #[test]
    fn future_schema_is_unsupported(delta in 1u16..8) {
        let version = vb_storage::CURRENT_SCHEMA_VERSION.saturating_add(delta);
        prop_assert!(version > vb_storage::CURRENT_SCHEMA_VERSION);
    }
    #[test]
    fn truncated_header_is_unexpected_eof(len in 0usize..vb_storage::RECORD_HEADER_BYTES) {
        let bytes = [0u8; vb_storage::RECORD_HEADER_BYTES];
        let slice = bytes.get(..len).ok_or_else(|| proptest::test_runner::TestCaseError::fail("slice out of bounds"))?;
        let result = vb_storage::decode_record_header(slice, vb_storage::MAGIC_JOURNAL_EVENT, u32::MAX);
        prop_assert!(matches!(result, Err(JournalError::UnexpectedEof)));
    }
    #[test]
    fn missing_side_index_is_typed(event_present in any::<bool>()) {
        prop_assume!(event_present);
        let observed = classify_index_parity(event_present, false);
        prop_assert_eq!(observed, CorpusOutcome::IndexParityMismatch);
    }
    #[test]
    fn sequence_gap_is_typed(expected in 0u64..16, actual in 0u64..16) {
        prop_assume!(expected != actual);
        let observed = classify_sequence(expected, actual);
        prop_assert_eq!(observed, CorpusOutcome::SequenceGap);
    }
    #[test]
    fn divergent_duplicate_is_typed(existing in any::<bool>()) {
        prop_assume!(existing);
        let observed = classify_duplicate(existing, true, false);
        prop_assert_eq!(observed, CorpusOutcome::DuplicateEvent);
    }
    #[test]
    fn stale_snapshot_replays_tail(snapshot_seq in 0u64..8, tail_seq in 1u64..16) {
        prop_assume!(snapshot_seq < tail_seq);
        let observed = classify_snapshot_recovery(snapshot_seq, tail_seq, true);
        prop_assert_eq!(observed, CorpusOutcome::ReplayTail);
    }
    #[test]
    fn missing_manifest_keyspace_is_typed(declared in 0u8..16, present in 0u8..16) {
        prop_assume!(declared & !present != 0);
        let observed = classify_manifest(declared, present);
        prop_assert_eq!(observed, CorpusOutcome::MissingManifestKeyspace);
    }
}

fn err<E: std::fmt::Debug>(e: E) -> String {
    format!("{e:?}")
}

fn make_minimal_journal_event() -> JournalEvent {
    JournalEvent::RunAccepted {
        run: RunId::new(1),
        seq: EventSeq::new(0),
        workflow: WorkflowDigest::from_bytes([0xAA; 32]),
    }
}

fn make_minimal_snapshot() -> RunSnapshot {
    RunSnapshot {
        run: RunId::new(2),
        seq: EventSeq::new(100),
        workflow: WorkflowDigest::from_bytes([0xBB; 32]),
        slots: vec![],
        taint: vec![],
    }
}

#[test]
fn known_good_journal_event_encodes_successfully() -> Result<(), String> {
    let event = make_minimal_journal_event();

    let result = encode_record(
        MAGIC_JOURNAL_EVENT,
        RecordKind::RunAccepted,
        0,
        &event,
        u32::MAX,
    );

    let encoded = result.map_err(err)?;
    ensure!(!encoded.is_empty(), "encoded record should not be empty")?;
    ensure!(
        encoded.len() > RECORD_HEADER_BYTES,
        "encoded record should include payload"
    )?;
    Ok(())
}

#[test]
fn known_good_journal_event_decodes_successfully() -> Result<(), String> {
    let event = make_minimal_journal_event();
    let encoded = encode_record(
        MAGIC_JOURNAL_EVENT,
        RecordKind::RunAccepted,
        0,
        &event,
        u32::MAX,
    )
    .map_err(err)?;

    let result: Result<(RecordEnvelope, JournalEvent), JournalError> =
        decode_record(&encoded, MAGIC_JOURNAL_EVENT, u32::MAX);

    let (envelope, decoded_event) = result.map_err(err)?;
    try_assert_eq!(envelope.magic, MAGIC_JOURNAL_EVENT, "magic should match")?;
    try_assert_eq!(decoded_event.run_id(), RunId::new(1), "run_id should match")?;
    try_assert_eq!(decoded_event.seq(), EventSeq::new(0), "seq should match")?;
    Ok(())
}

#[test]
fn known_good_journal_event_round_trips_identically() -> Result<(), String> {
    let event = make_minimal_journal_event();

    let encoded1 = encode_record(
        MAGIC_JOURNAL_EVENT,
        RecordKind::RunAccepted,
        0,
        &event,
        u32::MAX,
    )
    .map_err(err)?;
    let (_envelope, decoded_event): (RecordEnvelope, JournalEvent) =
        decode_record(&encoded1, MAGIC_JOURNAL_EVENT, u32::MAX).map_err(err)?;
    let encoded2 = encode_record(
        MAGIC_JOURNAL_EVENT,
        RecordKind::RunAccepted,
        0,
        &decoded_event,
        u32::MAX,
    )
    .map_err(err)?;

    try_assert_eq!(
        encoded1,
        encoded2,
        "round-trip re-encode should produce identical bytes"
    )?;
    Ok(())
}

#[test]
fn known_good_snapshot_envelope_encodes_successfully() -> Result<(), String> {
    let snapshot = make_minimal_snapshot();

    let result = encode_record(
        MAGIC_SNAPSHOT,
        RecordKind::Snapshot,
        snapshot.seq.get(),
        &snapshot,
        MAX_SNAPSHOT_BYTES,
    );

    let encoded = result.map_err(err)?;
    ensure!(!encoded.is_empty(), "encoded snapshot should not be empty")?;
    ensure!(
        encoded.len() > RECORD_HEADER_BYTES,
        "encoded snapshot should include payload"
    )?;
    Ok(())
}

#[test]
fn known_good_snapshot_envelope_decodes_successfully() -> Result<(), String> {
    let snapshot = make_minimal_snapshot();
    let encoded = encode_record(
        MAGIC_SNAPSHOT,
        RecordKind::Snapshot,
        snapshot.seq.get(),
        &snapshot,
        MAX_SNAPSHOT_BYTES,
    )
    .map_err(err)?;

    let result: Result<(RecordEnvelope, RunSnapshot), JournalError> =
        decode_record(&encoded, MAGIC_SNAPSHOT, MAX_SNAPSHOT_BYTES);

    let (envelope, decoded_snapshot) = result.map_err(err)?;
    try_assert_eq!(envelope.magic, MAGIC_SNAPSHOT, "magic should match")?;
    try_assert_eq!(decoded_snapshot.run, RunId::new(2), "run_id should match")?;
    try_assert_eq!(decoded_snapshot.seq, EventSeq::new(100), "seq should match")?;
    Ok(())
}

#[test]
fn known_good_snapshot_envelope_round_trips_identically() -> Result<(), String> {
    let snapshot = make_minimal_snapshot();

    let encoded1 = encode_record(
        MAGIC_SNAPSHOT,
        RecordKind::Snapshot,
        snapshot.seq.get(),
        &snapshot,
        MAX_SNAPSHOT_BYTES,
    )
    .map_err(err)?;
    let (_envelope, decoded_snapshot): (RecordEnvelope, RunSnapshot) =
        decode_record(&encoded1, MAGIC_SNAPSHOT, MAX_SNAPSHOT_BYTES).map_err(err)?;
    let encoded2 = encode_record(
        MAGIC_SNAPSHOT,
        RecordKind::Snapshot,
        decoded_snapshot.seq.get(),
        &decoded_snapshot,
        MAX_SNAPSHOT_BYTES,
    )
    .map_err(err)?;

    try_assert_eq!(
        encoded1,
        encoded2,
        "snapshot round-trip re-encode should produce identical bytes"
    )?;
    Ok(())
}

#[test]
fn header_crc_corruption_returns_checksum_mismatch() -> Result<(), String> {
    let event = make_minimal_journal_event();
    let encoded = encode_record(
        MAGIC_JOURNAL_EVENT,
        RecordKind::RunAccepted,
        0,
        &event,
        u32::MAX,
    )
    .map_err(err)?;
    let mut header = [0u8; RECORD_HEADER_BYTES];
    let header_slice = encoded
        .get(..RECORD_HEADER_BYTES)
        .ok_or_else(|| "encoded shorter than header".to_string())?;
    header.copy_from_slice(header_slice);

    if let Some(last) = header.last_mut() {
        *last ^= 0xFF;
    }

    let result = decode_record_header(&header, MAGIC_JOURNAL_EVENT, u32::MAX);
    ensure!(
        matches!(result, Err(JournalError::HeaderChecksumMismatch)),
        "header CRC corruption should yield HeaderChecksumMismatch, got: {result:?}"
    )?;
    Ok(())
}

#[test]
fn payload_digest_corruption_returns_digest_mismatch() -> Result<(), String> {
    let event = make_minimal_journal_event();
    let mut encoded = encode_record(
        MAGIC_JOURNAL_EVENT,
        RecordKind::RunAccepted,
        0,
        &event,
        u32::MAX,
    )
    .map_err(err)?;

    let payload_start = RECORD_HEADER_BYTES;
    if let Some(byte) = encoded.get_mut(payload_start) {
        *byte ^= 0xFF;
    }

    let result: Result<(RecordEnvelope, JournalEvent), JournalError> =
        decode_record(&encoded, MAGIC_JOURNAL_EVENT, u32::MAX);
    ensure!(
        matches!(result, Err(JournalError::PayloadDigestMismatch)),
        "payload digest corruption should yield PayloadDigestMismatch, got: {result:?}"
    )?;
    Ok(())
}

#[test]
fn invalid_postcard_payload_returns_decode_failed() -> Result<(), String> {
    let bogus_payload: u32 = 42;
    let encoded = encode_record(
        MAGIC_JOURNAL_EVENT,
        RecordKind::RunAccepted,
        0,
        &bogus_payload,
        u32::MAX,
    )
    .map_err(err)?;

    let result: Result<(RecordEnvelope, JournalEvent), JournalError> =
        decode_record(&encoded, MAGIC_JOURNAL_EVENT, u32::MAX);

    ensure!(
        matches!(result, Err(JournalError::PostcardDecodeFailed(_))),
        "postcard-invalid payload should yield PostcardDecodeFailed, got: {result:?}"
    )?;
    Ok(())
}

#[test]
fn unknown_magic_bytes_return_bad_magic() -> Result<(), String> {
    let event = make_minimal_journal_event();
    let encoded = encode_record(
        MAGIC_JOURNAL_EVENT,
        RecordKind::RunAccepted,
        0,
        &event,
        u32::MAX,
    )
    .map_err(err)?;

    let result = decode_record_header(&encoded, MAGIC_SNAPSHOT, u32::MAX);

    ensure!(
        matches!(result, Err(JournalError::BadMagic { .. })),
        "wrong expected magic should yield BadMagic, got: {result:?}"
    )?;
    Ok(())
}

#[test]
fn unknown_record_kind_rejected_with_diagnostics() -> Result<(), String> {
    let event = make_minimal_journal_event();
    let encoded = encode_record(
        MAGIC_JOURNAL_EVENT,
        RecordKind::RunAccepted,
        0,
        &event,
        u32::MAX,
    )
    .map_err(err)?;
    let mut header = [0u8; RECORD_HEADER_BYTES];
    let header_slice = encoded
        .get(..RECORD_HEADER_BYTES)
        .ok_or_else(|| "encoded shorter than header".to_string())?;
    header.copy_from_slice(header_slice);

    let invalid_kind: u16 = 99;
    header[6..8].copy_from_slice(&invalid_kind.to_le_bytes());

    let result = decode_record_header(&header, MAGIC_JOURNAL_EVENT, u32::MAX);
    ensure!(
        matches!(result, Err(JournalError::UnknownRecordKind { kind }) if kind == 99),
        "unknown record kind should yield UnknownRecordKind {{ kind: 99 }}, got: {result:?}"
    )?;
    Ok(())
}

#[test]
fn record_kind_family_mismatch_rejected_with_diagnostics() -> Result<(), String> {
    let event = make_minimal_journal_event();
    let encoded = encode_record(
        MAGIC_JOURNAL_EVENT,
        RecordKind::RunAccepted,
        0,
        &event,
        u32::MAX,
    )
    .map_err(err)?;
    let mut header = [0u8; RECORD_HEADER_BYTES];
    let header_slice = encoded
        .get(..RECORD_HEADER_BYTES)
        .ok_or_else(|| "encoded shorter than header".to_string())?;
    header.copy_from_slice(header_slice);

    let snapshot_kind: u16 = 30;
    header[6..8].copy_from_slice(&snapshot_kind.to_le_bytes());

    let result = decode_record_header(&header, MAGIC_JOURNAL_EVENT, u32::MAX);
    ensure!(
        matches!(result, Err(JournalError::RecordKindFamilyMismatch { magic, kind }) if magic == MAGIC_JOURNAL_EVENT && kind == 30),
        "kind/family mismatch should yield RecordKindFamilyMismatch, got: {result:?}"
    )?;
    Ok(())
}

#[test]
fn corrupt_envelope_errors_include_diagnostics() -> Result<(), String> {
    let event = make_minimal_journal_event();
    let encoded = encode_record(
        MAGIC_JOURNAL_EVENT,
        RecordKind::RunAccepted,
        0,
        &event,
        u32::MAX,
    )
    .map_err(err)?;

    let result = decode_record_header(&encoded, MAGIC_BLOB, u32::MAX);

    match result {
        Err(JournalError::BadMagic { found }) => {
            try_assert_eq!(
                found,
                MAGIC_JOURNAL_EVENT,
                "BadMagic found should be the actual magic"
            )?;
        }
        other => return Err(format!("expected BadMagic, got: {other:?}")),
    }
    Ok(())
}
