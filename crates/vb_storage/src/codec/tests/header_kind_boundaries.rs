#[test]
fn decode_header_rejects_header_length_mismatch() -> crate::test_assertions::TestResult {
    let event = JournalEvent::RunCancelled {
        run: RunId::new(1),
        seq: EventSeq::new(0),
        attempt: 1,
        reason: None,
    };
    let mut bytes = encode_record(
        MAGIC_JOURNAL_EVENT,
        RecordKind::RunCancelled,
        0,
        &event,
        MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
    )?;
    let wrong_len: u32 = 99;
    let len_bytes = wrong_len.to_le_bytes();
    if let Some(slice) = bytes.get_mut(8..12) {
        slice.copy_from_slice(&len_bytes);
    }
    let checksum = crc32c::crc32c(
        bytes
            .get(..CRC_OFFSET)
            .ok_or("bytes fixture index out of range")?,
    );
    let crc_bytes = checksum.to_le_bytes();
    if let Some(slice) = bytes.get_mut(CRC_OFFSET..CRC_OFFSET.saturating_add(4)) {
        slice.copy_from_slice(&crc_bytes);
    }
    let result =
        decode_record::<JournalEvent>(&bytes, MAGIC_JOURNAL_EVENT, MAX_JOURNAL_EVENT_PAYLOAD_BYTES);
    check_condition!(
        matches!(result, Err(JournalError::HeaderLengthMismatch { .. })),
        "wrong header len must yield HeaderLengthMismatch, got {:?}",
        result
    );
    Ok(())
}

#[test]
fn decode_header_rejects_payload_exceeding_max() -> crate::test_assertions::TestResult {
    let event = JournalEvent::RunCancelled {
        run: RunId::new(1),
        seq: EventSeq::new(0),
        attempt: 1,
        reason: None,
    };
    let bytes = encode_record(
        MAGIC_JOURNAL_EVENT,
        RecordKind::RunCancelled,
        0,
        &event,
        MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
    )?;
    let result = decode_record::<JournalEvent>(&bytes, MAGIC_JOURNAL_EVENT, 1);
    check_condition!(
        matches!(result, Err(JournalError::PayloadTooLarge { .. })),
        "payload exceeding max must yield PayloadTooLarge, got {:?}",
        result
    );
    Ok(())
}

#[test]
fn decode_record_header_preserves_error_precedence_before_invalid_later_fields()
-> crate::test_assertions::TestResult {
    // Each header also has an invalid header length, oversized payload, and stale CRC.
    // The earlier schema/kind/family checks must remain the reported error.
    let mut bad_version =
        encode_record_header(MAGIC_JOURNAL_EVENT, RecordKind::RunAccepted, 0, &[], 1024)?;
    bad_version
        .get_mut(4..6)
        .ok_or("version fixture index out of range")?
        .copy_from_slice(&0_u16.to_le_bytes());
    bad_version
        .get_mut(6..8)
        .ok_or("kind fixture index out of range")?
        .copy_from_slice(&u16::MAX.to_le_bytes());
    bad_version
        .get_mut(8..12)
        .ok_or("header length fixture index out of range")?
        .copy_from_slice(&0_u32.to_le_bytes());
    bad_version
        .get_mut(12..16)
        .ok_or("payload fixture index out of range")?
        .copy_from_slice(&u32::MAX.to_le_bytes());
    let result = decode_record_header(&bad_version, MAGIC_JOURNAL_EVENT, 1024);
    check_condition!(
        matches!(
            result,
            Err(JournalError::MigrationRequired {
                from: 0,
                to: CURRENT_SCHEMA_VERSION
            })
        ),
        "bad schema must precede invalid kind and later fields, got {result:?}"
    );

    let mut unknown_kind =
        encode_record_header(MAGIC_JOURNAL_EVENT, RecordKind::RunAccepted, 0, &[], 1024)?;
    unknown_kind
        .get_mut(6..8)
        .ok_or("kind fixture index out of range")?
        .copy_from_slice(&u16::MAX.to_le_bytes());
    unknown_kind
        .get_mut(8..12)
        .ok_or("header length fixture index out of range")?
        .copy_from_slice(&0_u32.to_le_bytes());
    unknown_kind
        .get_mut(12..16)
        .ok_or("payload fixture index out of range")?
        .copy_from_slice(&u32::MAX.to_le_bytes());
    let result = decode_record_header(&unknown_kind, MAGIC_JOURNAL_EVENT, 1024);
    check_condition!(
        matches!(
            result,
            Err(JournalError::UnknownRecordKind { kind: u16::MAX })
        ),
        "unknown kind must precede invalid later fields, got {result:?}"
    );

    let mut wrong_family =
        encode_record_header(MAGIC_SNAPSHOT, RecordKind::Snapshot, 0, &[], 1024)?;
    wrong_family
        .get_mut(0..4)
        .ok_or("magic fixture index out of range")?
        .copy_from_slice(&MAGIC_JOURNAL_EVENT.to_le_bytes());
    wrong_family
        .get_mut(8..12)
        .ok_or("header length fixture index out of range")?
        .copy_from_slice(&0_u32.to_le_bytes());
    wrong_family
        .get_mut(12..16)
        .ok_or("payload fixture index out of range")?
        .copy_from_slice(&u32::MAX.to_le_bytes());
    let result = decode_record_header(&wrong_family, MAGIC_JOURNAL_EVENT, 1024);
    check_condition!(
        matches!(result, Err(JournalError::RecordKindFamilyMismatch { .. })),
        "wrong family must precede invalid later fields, got {result:?}"
    );
    Ok(())
}

#[test]
fn all_magic_constants_are_distinct() {
    let magics = [
        MAGIC_WORKFLOW_SOURCE,
        MAGIC_COMPILED_ARTIFACT,
        MAGIC_JOURNAL_EVENT,
        MAGIC_SNAPSHOT,
        MAGIC_BLOB,
        MAGIC_INDEX_RECORD,
    ];
    for (i, &a) in magics.iter().enumerate() {
        for (j, &b) in magics.iter().enumerate() {
            if i != j {
                assert_ne!(
                    a, b,
                    "magic at index {i} must differ from magic at index {j}"
                );
            }
        }
    }
}

#[test]
fn magic_bytes_match_ascii_sentinels() {
    assert_eq!(MAGIC_WORKFLOW_SOURCE, 0x5642_5352);
    assert_eq!(MAGIC_COMPILED_ARTIFACT, 0x5642_4952);
    assert_eq!(MAGIC_JOURNAL_EVENT, 0x5642_4A45);
    assert_eq!(MAGIC_SNAPSHOT, 0x5642_534E);
    assert_eq!(MAGIC_BLOB, 0x5642_424C);
    assert_eq!(MAGIC_INDEX_RECORD, 0x5642_4958);
}

#[test]
fn record_kind_ids_are_distinct() {
    let kinds = [
        RecordKind::WorkflowSource,
        RecordKind::CompiledIr,
        RecordKind::RunHeader,
        RecordKind::RunAccepted,
        RecordKind::StepStarted,
        RecordKind::StepSucceeded,
        RecordKind::SlotWritten,
        RecordKind::ActionScheduled,
        RecordKind::ActionScheduledTicket,
        RecordKind::ActionCompleted,
        RecordKind::ActionCompletedEnvelope,
        RecordKind::ActionFailed,
        RecordKind::WaitScheduled,
        RecordKind::AskScheduled,
        RecordKind::AskAnswered,
        RecordKind::RetryScheduled,
        RecordKind::StepFailed,
        RecordKind::RunCancelled,
        RecordKind::RunFinished,
        RecordKind::RunFailed,
        RecordKind::RunAdmission,
        RecordKind::RunResumed,
        RecordKind::RunRetried,
        RecordKind::RunAnswered,
        RecordKind::RunKilled,
        RecordKind::AskTimedOut,
        RecordKind::Snapshot,
        RecordKind::WaitResolved,
        RecordKind::ActionAbandoned,
        RecordKind::Blob,
        RecordKind::IndexUpdate,
    ];
    let mut seen = std::collections::HashSet::new();
    for kind in &kinds {
        let id = kind.id();
        assert!(
            seen.insert(id),
            "RecordKind::{kind:?} produced duplicate id {id}"
        );
    }
    assert_eq!(seen.len(), kinds.len(), "all kind ids must be unique");
}

#[test]
fn record_kind_ids_match_discriminant_values() {
    assert_eq!(RecordKind::WorkflowSource.id(), 1);
    assert_eq!(RecordKind::CompiledIr.id(), 2);
    assert_eq!(RecordKind::RunHeader.id(), 3);
    assert_eq!(RecordKind::RunAccepted.id(), 10);
    assert_eq!(RecordKind::StepStarted.id(), 11);
    assert_eq!(RecordKind::SlotWritten.id(), 12);
    assert_eq!(RecordKind::ActionScheduled.id(), 13);
    assert_eq!(RecordKind::ActionCompleted.id(), 14);
    assert_eq!(RecordKind::ActionFailed.id(), 15);
    assert_eq!(RecordKind::WaitScheduled.id(), 16);
    assert_eq!(RecordKind::AskScheduled.id(), 17);
    assert_eq!(RecordKind::AskAnswered.id(), 18);
    assert_eq!(RecordKind::RetryScheduled.id(), 19);
    assert_eq!(RecordKind::StepFailed.id(), 20);
    assert_eq!(RecordKind::RunCancelled.id(), 21);
    assert_eq!(RecordKind::RunFinished.id(), 22);
    assert_eq!(RecordKind::RunFailed.id(), 23);
    assert_eq!(RecordKind::RunAdmission.id(), 24);
    assert_eq!(RecordKind::RunResumed.id(), 25);
    assert_eq!(RecordKind::RunRetried.id(), 26);
    assert_eq!(RecordKind::RunAnswered.id(), 27);
    assert_eq!(RecordKind::RunKilled.id(), 28);
    assert_eq!(RecordKind::AskTimedOut.id(), 29);
    assert_eq!(RecordKind::Snapshot.id(), 30);
    assert_eq!(RecordKind::WaitResolved.id(), 31);
    assert_eq!(RecordKind::ActionAbandoned.id(), 32);
    assert_eq!(RecordKind::StepSucceeded.id(), 33);
    assert_eq!(RecordKind::ActionScheduledTicket.id(), 34);
    assert_eq!(RecordKind::ActionCompletedEnvelope.id(), 35);
    assert_eq!(RecordKind::RetryCheckpoint.id(), 37);
    assert_eq!(RecordKind::Blob.id(), 40);
    assert_eq!(RecordKind::IndexUpdate.id(), 50);
}

#[test]
fn encode_rejects_compiled_ir_kind_with_workflow_source_magic() {
    let record = WorkflowSourceRecord {
        digest: WorkflowDigest::from_bytes([0; DIGEST_BYTES]),
        source: vec![1],
    };
    let result = encode_record(
        MAGIC_WORKFLOW_SOURCE,
        RecordKind::CompiledIr,
        0,
        &record,
        128,
    );
    assert!(
        matches!(result, Err(JournalError::RecordKindFamilyMismatch { .. })),
        "CompiledIr kind with MAGIC_WORKFLOW_SOURCE must fail, got {result:?}"
    );
}

#[test]
fn encode_rejects_workflow_source_kind_with_compiled_ir_magic() {
    let record = WorkflowSourceRecord {
        digest: WorkflowDigest::from_bytes([0; DIGEST_BYTES]),
        source: vec![1],
    };
    let result = encode_record(
        MAGIC_COMPILED_ARTIFACT,
        RecordKind::WorkflowSource,
        0,
        &record,
        128,
    );
    assert!(
        matches!(result, Err(JournalError::RecordKindFamilyMismatch { .. })),
        "WorkflowSource kind with MAGIC_COMPILED_ARTIFACT must fail, got {result:?}"
    );
}

#[test]
fn encode_rejects_snapshot_kind_with_blob_magic() {
    let record = WorkflowSourceRecord {
        digest: WorkflowDigest::from_bytes([0; DIGEST_BYTES]),
        source: vec![1],
    };
    let result = encode_record(MAGIC_BLOB, RecordKind::Snapshot, 0, &record, 128);
    assert!(
        matches!(result, Err(JournalError::RecordKindFamilyMismatch { .. })),
        "Snapshot kind with MAGIC_BLOB must fail, got {result:?}"
    );
}

#[test]
fn encode_rejects_blob_kind_with_journal_event_magic() {
    let record = WorkflowSourceRecord {
        digest: WorkflowDigest::from_bytes([0; DIGEST_BYTES]),
        source: vec![1],
    };
    let result = encode_record(MAGIC_JOURNAL_EVENT, RecordKind::Blob, 0, &record, 128);
    assert!(
        matches!(result, Err(JournalError::RecordKindFamilyMismatch { .. })),
        "Blob kind with MAGIC_JOURNAL_EVENT must fail, got {result:?}"
    );
}

#[test]
fn encode_rejects_run_header_kind_with_snapshot_magic() {
    let record = WorkflowSourceRecord {
        digest: WorkflowDigest::from_bytes([0; DIGEST_BYTES]),
        source: vec![1],
    };
    let result = encode_record(MAGIC_SNAPSHOT, RecordKind::RunHeader, 0, &record, 128);
    assert!(
        matches!(result, Err(JournalError::RecordKindFamilyMismatch { .. })),
        "RunHeader kind with MAGIC_SNAPSHOT must fail, got {result:?}"
    );
}

#[test]
fn encode_rejects_payload_one_byte_over_max() -> crate::test_assertions::TestResult {
    let event = JournalEvent::RunCancelled {
        run: RunId::new(0),
        seq: EventSeq::new(0),
        attempt: 1,
        reason: None,
    };
    let probe = encode_record(
        MAGIC_JOURNAL_EVENT,
        RecordKind::RunCancelled,
        0,
        &event,
        MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
    )?;
    let payload_len = probe.len().saturating_sub(RECORD_HEADER_BYTES);
    let max_len = u32::try_from(payload_len.saturating_sub(1)).unwrap_or(u32::MAX);
    let result = encode_record(
        MAGIC_JOURNAL_EVENT,
        RecordKind::RunCancelled,
        0,
        &event,
        max_len,
    );
    check_condition!(
        matches!(result, Err(JournalError::PayloadTooLarge { len, max }) if len == u32::try_from(payload_len).unwrap_or(u32::MAX) && max == max_len),
        "payload one byte over max must be rejected with exact sizes, got {result:?}"
    );
    Ok(())
}

#[test]
fn decode_rejects_trailing_bytes_beyond_declared_payload() -> crate::test_assertions::TestResult {
    let event = JournalEvent::RunCancelled {
        run: RunId::new(1),
        seq: EventSeq::new(0),
        attempt: 1,
        reason: None,
    };
    let mut bytes = encode_record(
        MAGIC_JOURNAL_EVENT,
        RecordKind::RunCancelled,
        0,
        &event,
        MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
    )?;
    bytes.push(0xFF);
    bytes.push(0xFE);
    bytes.push(0xFD);
    let result =
        decode_record::<JournalEvent>(&bytes, MAGIC_JOURNAL_EVENT, MAX_JOURNAL_EVENT_PAYLOAD_BYTES);
    check_condition!(
        matches!(
            result,
            Err(JournalError::PostcardDecodeFailed(
                postcard::Error::DeserializeBadEncoding
            ))
        ),
        "bytes beyond RECORD_HEADER_BYTES + payload_len must be rejected, got {result:?}"
    );
    Ok(())
}

#[test]
fn decode_rejects_header_only_input_with_nonzero_payload_len() -> crate::test_assertions::TestResult
{
    let event = JournalEvent::RunCancelled {
        run: RunId::new(1),
        seq: EventSeq::new(0),
        attempt: 1,
        reason: None,
    };
    let full = encode_record(
        MAGIC_JOURNAL_EVENT,
        RecordKind::RunCancelled,
        0,
        &event,
        MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
    )?;
    let header_only = full
        .get(..RECORD_HEADER_BYTES)
        .ok_or("full fixture index out of range")?;
    let result = decode_record::<JournalEvent>(
        header_only,
        MAGIC_JOURNAL_EVENT,
        MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
    );
    check_condition!(
        matches!(result, Err(JournalError::UnexpectedEof)),
        "header-only with nonzero payload_len must yield UnexpectedEof, got {:?}",
        result
    );
    Ok(())
}

#[test]
fn decode_rejects_mismatched_digest_in_header() -> crate::test_assertions::TestResult {
    let event = JournalEvent::RunCancelled {
        run: RunId::new(1),
        seq: EventSeq::new(0),
        attempt: 1,
        reason: None,
    };
    let mut bytes = encode_record(
        MAGIC_JOURNAL_EVENT,
        RecordKind::RunCancelled,
        0,
        &event,
        MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
    )?;
    let digest_offset = 24;
    if let Some(byte) = bytes.get_mut(digest_offset) {
        *byte = byte.wrapping_add(1);
    }
    let checksum = crc32c::crc32c(
        bytes
            .get(..CRC_OFFSET)
            .ok_or("bytes fixture index out of range")?,
    );
    let crc_bytes = checksum.to_le_bytes();
    if let Some(slice) = bytes.get_mut(CRC_OFFSET..CRC_OFFSET.saturating_add(4)) {
        slice.copy_from_slice(&crc_bytes);
    }
    let result =
        decode_record::<JournalEvent>(&bytes, MAGIC_JOURNAL_EVENT, MAX_JOURNAL_EVENT_PAYLOAD_BYTES);
    check_condition!(
        matches!(result, Err(JournalError::PayloadDigestMismatch)),
        "corrupted digest must yield PayloadDigestMismatch, got {:?}",
        result
    );
    Ok(())
}

#[test]
fn encode_accepts_run_header_kind_with_index_record_magic() -> crate::test_assertions::TestResult {
    let record = crate::records::RunHeaderRecord {
        run: RunId::new(1),
        workflow_id: vb_core::WorkflowId::new(1),
        compiled_digest: WorkflowDigest::from_bytes([0; DIGEST_BYTES]),
        status: 0,
        accepted_at_ms: 100,
    };
    let result = encode_record(
        MAGIC_INDEX_RECORD,
        RecordKind::RunHeader,
        1,
        &record,
        MAX_RUN_HEADER_BYTES,
    );
    check_condition!(
        result.is_ok(),
        "RunHeader (kind 3) should be accepted by MAGIC_INDEX_RECORD"
    );
    Ok(())
}

#[test]
fn step_succeeded_event_maps_to_unique_kind() {
    let event = JournalEvent::StepSucceeded {
        run: RunId::new(1),
        seq: EventSeq::new(0),
        step: StepIdx::new(0),
        output: SlotIdx::new(0),
    };
    assert_eq!(
        event.record_kind(),
        RecordKind::StepSucceeded,
        "StepSucceeded event should map to its unique record kind"
    );
}

#[test]
fn encode_record_header_with_empty_payload() -> crate::test_assertions::TestResult {
    let payload: &[u8] = &[];
    let header = encode_record_header(MAGIC_BLOB, RecordKind::Blob, 0, payload, 1024)?;
    let decoded = decode_record_header(&header, MAGIC_BLOB, 1024)?;
    check_assert_eq!(
        decoded.payload_len,
        0,
        "empty payload should report zero length"
    );
    check_assert_eq!(decoded.magic, MAGIC_BLOB);
    Ok(())
}

#[test]
fn header_roundtrip_preserves_sequence_and_kind() -> crate::test_assertions::TestResult {
    let payload = b"test";
    let sequence: u64 = 0xDEAD_BEEF_CAFE_BABE;
    let header = encode_record_header(
        MAGIC_WORKFLOW_SOURCE,
        RecordKind::WorkflowSource,
        sequence,
        payload,
        1024,
    )?;
    let decoded = decode_record_header(&header, MAGIC_WORKFLOW_SOURCE, 1024)?;
    check_assert_eq!(
        decoded.sequence,
        sequence,
        "sequence must survive round-trip"
    );
    check_assert_eq!(decoded.record_kind, RecordKind::WorkflowSource.id());
    check_assert_eq!(decoded.schema_version, CURRENT_SCHEMA_VERSION);
    check_assert_eq!(decoded.header_len, RECORD_HEADER_LEN);
    Ok(())
}

#[test]
fn encode_decode_roundtrip_minimum_valid_run_accepted() -> crate::test_assertions::TestResult {
    let event = JournalEvent::RunAccepted {
        run: RunId::new(1),
        seq: EventSeq::new(0),
        workflow: WorkflowDigest::from_bytes([0; DIGEST_BYTES]),
    };
    let bytes = encode_record(
        MAGIC_JOURNAL_EVENT,
        RecordKind::RunAccepted,
        0,
        &event,
        MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
    )?;
    let (envelope, decoded) = decode_record::<JournalEvent>(
        &bytes,
        MAGIC_JOURNAL_EVENT,
        MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
    )?;
    check_assert_eq!(envelope.magic, MAGIC_JOURNAL_EVENT);
    check_assert_eq!(envelope.record_kind, RecordKind::RunAccepted.id());
    check_assert_eq!(envelope.sequence, 0);
    check_assert_eq!(decoded, event);
    Ok(())
}

#[test]
fn encode_decode_roundtrip_max_field_values() -> crate::test_assertions::TestResult {
    let event = JournalEvent::RunAccepted {
        run: RunId::new(u64::MAX),
        seq: EventSeq::new(u64::MAX - 1),
        workflow: WorkflowDigest::from_bytes([0xFF; DIGEST_BYTES]),
    };
    let bytes = encode_record(
        MAGIC_JOURNAL_EVENT,
        RecordKind::RunAccepted,
        u64::MAX - 1,
        &event,
        MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
    )?;
    let (envelope, decoded) = decode_record::<JournalEvent>(
        &bytes,
        MAGIC_JOURNAL_EVENT,
        MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
    )?;
    check_assert_eq!(envelope.sequence, u64::MAX - 1);
    check_assert_eq!(decoded, event);
    Ok(())
}

#[test]
fn encode_decode_roundtrip_slot_written_with_large_value() -> crate::test_assertions::TestResult {
    let large_value = vec![0xAB_u8; 1024];
    let event = JournalEvent::SlotWrittenEvent {
        run: RunId::new(1),
        seq: EventSeq::new(0),
        slot: SlotIdx::new(u16::MAX),
        value: Some(large_value.clone()),
        extra: None,
        attempt: 1,
    };
    let bytes = encode_record(
        MAGIC_JOURNAL_EVENT,
        RecordKind::SlotWritten,
        0,
        &event,
        MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
    )?;
    let (_, decoded) = decode_record::<JournalEvent>(
        &bytes,
        MAGIC_JOURNAL_EVENT,
        MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
    )?;
    check_assert_eq!(decoded, event);
    if let JournalEvent::SlotWrittenEvent { value: Some(v), .. } = decoded {
        check_assert_eq!(v.len(), large_value.len());
    } else {
        return Err("expected SlotWrittenEvent with value".into());
    }
    Ok(())
}

#[test]
fn decode_rejects_1_byte_input() {
    let result = decode_record::<JournalEvent>(
        &[0x56],
        MAGIC_JOURNAL_EVENT,
        MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
    );
    assert!(
        matches!(result, Err(JournalError::UnexpectedEof)),
        "1-byte input must yield UnexpectedEof, got {:?}",
        result
    );
}

#[test]
fn decode_rejects_4_byte_magic_only() {
    let magic_bytes = MAGIC_JOURNAL_EVENT.to_le_bytes();
    let result = decode_record::<JournalEvent>(
        &magic_bytes,
        MAGIC_JOURNAL_EVENT,
        MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
    );
    assert!(
        matches!(result, Err(JournalError::UnexpectedEof)),
        "4-byte (magic-only) input must yield UnexpectedEof, got {:?}",
        result
    );
}

#[test]
fn decode_rejects_59_byte_header_one_short() {
    let partial = [0u8; RECORD_HEADER_BYTES.saturating_sub(1)];
    let result = decode_record::<JournalEvent>(
        &partial,
        MAGIC_JOURNAL_EVENT,
        MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
    );
    assert!(
        matches!(result, Err(JournalError::UnexpectedEof)),
        "59-byte input (one byte short of header) must yield UnexpectedEof, got {:?}",
        result
    );
}

#[test]
fn encode_decode_header_with_zero_length_payload_roundtrip() -> crate::test_assertions::TestResult {
    let payload: &[u8] = &[];
    let header = encode_record_header(MAGIC_BLOB, RecordKind::Blob, 0, payload, 1024)?;
    let decoded = decode_record_header(&header, MAGIC_BLOB, 1024)?;
    check_assert_eq!(decoded.payload_len, 0);
    check_assert_eq!(decoded.magic, MAGIC_BLOB);
    check_assert_eq!(decoded.header_len, RECORD_HEADER_LEN);
    Ok(())
}

#[test]
fn multiple_sequential_encode_decode_cycles() -> crate::test_assertions::TestResult {
    let events: Vec<JournalEvent> = (0u8..10)
        .map(|i| JournalEvent::RunAccepted {
            run: RunId::new(u64::from(i) + 1),
            seq: EventSeq::new(u64::from(i)),
            workflow: WorkflowDigest::from_bytes([i; DIGEST_BYTES]),
        })
        .collect();

    for event in &events {
        let bytes = encode_record(
            MAGIC_JOURNAL_EVENT,
            RecordKind::RunAccepted,
            event.seq().get(),
            event,
            MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
        )?;
        let (_, decoded) = decode_record::<JournalEvent>(
            &bytes,
            MAGIC_JOURNAL_EVENT,
            MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
        )?;
        check_assert_eq!(decoded, *event);
    }
    Ok(())
}

#[test]
fn sequential_cycles_with_varying_kinds() -> crate::test_assertions::TestResult {
    let run = RunId::new(42);
    let digest = WorkflowDigest::from_bytes([0x55; DIGEST_BYTES]);

    let events = [
        JournalEvent::RunAccepted {
            run,
            seq: EventSeq::new(0),
            workflow: digest,
        },
        JournalEvent::StepStarted {
            run,
            seq: EventSeq::new(1),
            step: StepIdx::new(0),
            attempt: 1,
        },
        JournalEvent::RunCancelled {
            run,
            seq: EventSeq::new(2),
            attempt: 1,
            reason: None,
        },
        JournalEvent::RunFinished {
            run,
            seq: EventSeq::new(3),
            result: SlotIdx::new(0),
            attempt: 1,
        },
    ];

    let mut accumulated = Vec::new();
    for event in &events {
        let bytes = encode_record(
            MAGIC_JOURNAL_EVENT,
            event.record_kind(),
            event.seq().get(),
            event,
            MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
        )?;
        accumulated.push(bytes);
    }

    for (i, bytes) in accumulated.iter().enumerate() {
        let (_, decoded) = decode_record::<JournalEvent>(
            bytes,
            MAGIC_JOURNAL_EVENT,
            MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
        )?;
        check_assert_eq!(
            decoded,
            *events.get(i).ok_or("events fixture index out of range")?,
            "mismatch at cycle {i}"
        );
    }
    Ok(())
}

#[test]
fn all_journal_event_kinds_encode_and_decode_correctly() -> crate::test_assertions::TestResult {
    let events_and_kinds = all_journal_event_cases()?;
    for (i, (event, expected_kind)) in events_and_kinds.iter().enumerate() {
        let bytes = encode_record(
            MAGIC_JOURNAL_EVENT,
            *expected_kind,
            event.seq().get(),
            event,
            MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
        )?;
        let (envelope, decoded) = decode_record::<JournalEvent>(
            &bytes,
            MAGIC_JOURNAL_EVENT,
            MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
        )?;
        check_assert_eq!(
            envelope.record_kind,
            expected_kind.id(),
            "kind mismatch at index {i}: expected {}, got {}",
            expected_kind.id(),
            envelope.record_kind,
        );
        check_assert_eq!(decoded, *event, "event mismatch at index {i}");
    }
    Ok(())
}

#[test]
fn kind_id_matches_wire_value_for_every_variant() {
    assert_eq!(RecordKind::WorkflowSource.id(), 1);
    assert_eq!(RecordKind::CompiledIr.id(), 2);
    assert_eq!(RecordKind::RunHeader.id(), 3);
    assert_eq!(RecordKind::RunAccepted.id(), 10);
    assert_eq!(RecordKind::StepStarted.id(), 11);
    assert_eq!(RecordKind::SlotWritten.id(), 12);
    assert_eq!(RecordKind::ActionScheduled.id(), 13);
    assert_eq!(RecordKind::ActionCompleted.id(), 14);
    assert_eq!(RecordKind::ActionFailed.id(), 15);
    assert_eq!(RecordKind::WaitScheduled.id(), 16);
    assert_eq!(RecordKind::AskScheduled.id(), 17);
    assert_eq!(RecordKind::AskAnswered.id(), 18);
    assert_eq!(RecordKind::RetryScheduled.id(), 19);
    assert_eq!(RecordKind::StepFailed.id(), 20);
    assert_eq!(RecordKind::RunCancelled.id(), 21);
    assert_eq!(RecordKind::RunFinished.id(), 22);
    assert_eq!(RecordKind::RunFailed.id(), 23);
    assert_eq!(RecordKind::RunAdmission.id(), 24);
    assert_eq!(RecordKind::RunResumed.id(), 25);
    assert_eq!(RecordKind::RunRetried.id(), 26);
    assert_eq!(RecordKind::RunAnswered.id(), 27);
    assert_eq!(RecordKind::RunKilled.id(), 28);
    assert_eq!(RecordKind::AskTimedOut.id(), 29);
    assert_eq!(RecordKind::Snapshot.id(), 30);
    assert_eq!(RecordKind::WaitResolved.id(), 31);
    assert_eq!(RecordKind::ActionAbandoned.id(), 32);
    assert_eq!(RecordKind::StepSucceeded.id(), 33);
    assert_eq!(RecordKind::ActionScheduledTicket.id(), 34);
    assert_eq!(RecordKind::ActionCompletedEnvelope.id(), 35);
    assert_eq!(RecordKind::RetryCheckpoint.id(), 37);
    assert_eq!(RecordKind::Blob.id(), 40);
    assert_eq!(RecordKind::IndexUpdate.id(), 50);
}

#[test]
fn decode_rejects_old_schema_version_with_migration_required() -> crate::test_assertions::TestResult
{
    let event = JournalEvent::RunCancelled {
        run: RunId::new(1),
        seq: EventSeq::new(0),
        attempt: 1,
        reason: None,
    };
    let mut bytes = encode_record(
        MAGIC_JOURNAL_EVENT,
        RecordKind::RunCancelled,
        0,
        &event,
        MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
    )?;
    let old_version: u16 = 0;
    let version_bytes = old_version.to_le_bytes();
    if let Some(slice) = bytes.get_mut(4..6) {
        slice.copy_from_slice(&version_bytes);
    }
    let checksum = crc32c::crc32c(
        bytes
            .get(..CRC_OFFSET)
            .ok_or("bytes fixture index out of range")?,
    );
    let crc_bytes = checksum.to_le_bytes();
    if let Some(slice) = bytes.get_mut(CRC_OFFSET..CRC_OFFSET.saturating_add(4)) {
        slice.copy_from_slice(&crc_bytes);
    }
    let result =
        decode_record::<JournalEvent>(&bytes, MAGIC_JOURNAL_EVENT, MAX_JOURNAL_EVENT_PAYLOAD_BYTES);
    check_condition!(
        matches!(result, Err(JournalError::MigrationRequired { from, to }) if from == 0 && to == CURRENT_SCHEMA_VERSION),
        "old schema must yield MigrationRequired, got {:?}",
        result
    );
    Ok(())
}

#[test]
fn every_event_variant_roundtrips_via_record_kind_method() -> crate::test_assertions::TestResult {
    let cases = all_journal_event_cases()?;
    for (i, (event, expected_kind)) in cases.iter().enumerate() {
        let kind = event.record_kind();
        check_assert_eq!(kind, *expected_kind, "record_kind mismatch at index {i}");
        let bytes = encode_record(
            MAGIC_JOURNAL_EVENT,
            kind,
            event.seq().get(),
            event,
            MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
        )?;
        check_assert_eq!(
            bytes.get(RECORD_HEADER_BYTES).copied(),
            Some(u8::try_from(kind.id()).unwrap_or(u8::MAX)),
            "first postcard payload tag must be stable RecordKind id at index {i}"
        );
        let (envelope, decoded) = decode_record::<JournalEvent>(
            &bytes,
            MAGIC_JOURNAL_EVENT,
            MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
        )?;
        check_assert_eq!(
            envelope.magic,
            MAGIC_JOURNAL_EVENT,
            "magic mismatch at index {i}"
        );
        check_assert_eq!(
            envelope.record_kind,
            kind.id(),
            "kind mismatch at index {i}"
        );
        check_assert_eq!(
            envelope.sequence,
            event.seq().get(),
            "sequence mismatch at index {i}"
        );
        check_assert_eq!(decoded, *event, "payload mismatch at index {i}");
    }
    Ok(())
}
