#![forbid(unsafe_code)]

#[cfg(not(test))]
const _BLACKHAT_SECURITY_TESTS_LOADED: () = ();

#[cfg(test)]
mod tests {
    use crate::{
        BlobRecord, CompiledIrRecord, DIGEST_BYTES, EventSeq, FjallJournal, JournalError,
        WorkflowSourceRecord,
        codec::{
            decode_record, decode_record_header, encode_record, encode_record_header,
            verify_digest_match,
        },
        constants::{
            CRC_OFFSET, CURRENT_SCHEMA_VERSION, MAGIC_BLOB, MAGIC_COMPILED_ARTIFACT,
            MAGIC_INDEX_RECORD, MAGIC_JOURNAL_EVENT, MAGIC_SNAPSHOT, MAX_BLOB_BYTES,
            MAX_JOURNAL_EVENT_PAYLOAD_BYTES, MAX_WORKFLOW_SOURCE_BYTES, RECORD_HEADER_BYTES,
        },
        events::JournalEvent,
        records::RecordKind,
    };
    use vb_core::{RunId, SlotIdx, WorkflowDigest};

    fn temp_journal() -> crate::test_assertions::TestResult<(tempfile::TempDir, FjallJournal)> {
        let temp = tempfile::tempdir()?;
        let journal = FjallJournal::open(temp.path(), None)?;
        Ok((temp, journal))
    }

    #[test]
    fn forged_workflow_source_digest_rejected() -> crate::test_assertions::TestResult {
        let (_temp, journal) = temp_journal()?;
        let forged_digest = WorkflowDigest::from_bytes([0xDE; 32]);
        let record = WorkflowSourceRecord {
            digest: forged_digest,
            source: b"this will not hash to 0xDE..DE".to_vec(),
        };
        let result = journal.put_workflow_source(&record);
        check_condition!(
            matches!(result, Err(JournalError::PayloadDigestMismatch)),
            "forged workflow source digest must be rejected, got {:?}",
            result
        );
        Ok(())
    }

    #[test]
    fn forged_blob_digest_rejected() -> crate::test_assertions::TestResult {
        let (_temp, journal) = temp_journal()?;
        let forged_digest = [0xAB; 32];
        let record = BlobRecord {
            digest: forged_digest,
            bytes: b"these bytes won't hash to 0xAB..AB".to_vec(),
        };
        let result = journal.put_blob(&record);
        check_condition!(
            matches!(result, Err(JournalError::PayloadDigestMismatch)),
            "forged blob digest must be rejected, got {:?}",
            result
        );
        Ok(())
    }

    #[test]
    fn batch_forged_workflow_source_digest_rejected() -> crate::test_assertions::TestResult {
        let (_temp, journal) = temp_journal()?;
        let forged_digest = WorkflowDigest::from_bytes([0xFF; 32]);
        let mut batch = journal.batch();
        let result = batch.put_workflow_source(&WorkflowSourceRecord {
            digest: forged_digest,
            source: b"not the right hash".to_vec(),
        });
        check_condition!(
            matches!(result, Err(JournalError::PayloadDigestMismatch)),
            "batch forged workflow source digest must be rejected, got {:?}",
            result
        );
        Ok(())
    }

    #[test]
    fn batch_forged_blob_digest_rejected() -> crate::test_assertions::TestResult {
        let (_temp, journal) = temp_journal()?;
        let mut batch = journal.batch();
        let result = batch.put_blob(&BlobRecord {
            digest: [0x11; 32],
            bytes: b"wrong hash".to_vec(),
        });
        check_condition!(
            matches!(result, Err(JournalError::PayloadDigestMismatch)),
            "batch forged blob digest must be rejected, got {:?}",
            result
        );
        Ok(())
    }

    #[test]
    fn valid_workflow_source_digest_accepted() -> crate::test_assertions::TestResult {
        let (_temp, journal) = temp_journal()?;
        let source = b"valid content".to_vec();
        let digest = WorkflowDigest::from_bytes(blake3::hash(&source).into());
        let record = WorkflowSourceRecord { digest, source };
        journal.put_workflow_source(&record)?;
        Ok(())
    }

    #[test]
    fn valid_blob_digest_accepted() -> crate::test_assertions::TestResult {
        let (_temp, journal) = temp_journal()?;
        let bytes = b"valid blob content".to_vec();
        let digest: [u8; DIGEST_BYTES] = blake3::hash(&bytes).into();
        let record = BlobRecord { digest, bytes };
        journal.put_blob(&record)?;
        Ok(())
    }

    #[test]
    fn batch_valid_workflow_source_digest_accepted() -> crate::test_assertions::TestResult {
        let (_temp, journal) = temp_journal()?;
        let source = b"valid batch content".to_vec();
        let digest = WorkflowDigest::from_bytes(blake3::hash(&source).into());
        let mut batch = journal.batch();
        batch.put_workflow_source(&WorkflowSourceRecord { digest, source })?;
        Ok(())
    }

    #[test]
    fn batch_valid_blob_digest_accepted() -> crate::test_assertions::TestResult {
        let (_temp, journal) = temp_journal()?;
        let bytes = b"valid batch blob".to_vec();
        let digest: [u8; DIGEST_BYTES] = blake3::hash(&bytes).into();
        let mut batch = journal.batch();
        batch.put_blob(&BlobRecord { digest, bytes })?;
        Ok(())
    }

    #[test]
    fn forged_compiled_ir_digest_rejected() -> crate::test_assertions::TestResult {
        let (_temp, journal) = temp_journal()?;
        let forged_digest = WorkflowDigest::from_bytes([0xC0; DIGEST_BYTES]);
        let record = CompiledIrRecord {
            digest: forged_digest,
            ir: b"compiled ir bytes that do not hash to 0xC0..C0".to_vec(),
        };
        let result = journal.put_compiled_ir(&record);
        check_condition!(
            matches!(result, Err(JournalError::PayloadDigestMismatch)),
            "forged compiled IR digest must be rejected, got {:?}",
            result
        );
        Ok(())
    }

    #[test]
    fn valid_compiled_ir_digest_accepted() -> crate::test_assertions::TestResult {
        let (_temp, journal) = temp_journal()?;
        let ir = b"valid compiled artifact".to_vec();
        let digest = WorkflowDigest::from_bytes(blake3::hash(&ir).into());
        let record = CompiledIrRecord {
            digest,
            ir: ir.clone(),
        };
        journal.put_compiled_ir(&record)?;
        let loaded = journal
            .compiled_ir(digest)?
            .ok_or("compiled IR should be readable after persist")?;
        check_assert_eq!(loaded.ir, ir);
        Ok(())
    }

    #[test]
    fn batch_forged_compiled_ir_digest_rejected() -> crate::test_assertions::TestResult {
        let (_temp, journal) = temp_journal()?;
        let forged_digest = WorkflowDigest::from_bytes([0xC1; DIGEST_BYTES]);
        let mut batch = journal.batch();
        let result = batch.put_compiled_ir(&CompiledIrRecord {
            digest: forged_digest,
            ir: b"forged batch ir payload".to_vec(),
        });
        check_condition!(
            matches!(result, Err(JournalError::PayloadDigestMismatch)),
            "batch forged compiled IR digest must be rejected, got {:?}",
            result
        );
        check_assert_eq!(
            batch.len(),
            0,
            "forged put must not increment the staged put count"
        );
        Ok(())
    }

    #[test]
    fn batch_valid_compiled_ir_digest_accepted() -> crate::test_assertions::TestResult {
        let (_temp, journal) = temp_journal()?;
        let ir = b"valid batch compiled artifact".to_vec();
        let digest = WorkflowDigest::from_bytes(blake3::hash(&ir).into());
        let mut batch = journal.batch();
        batch.put_compiled_ir(&CompiledIrRecord {
            digest,
            ir: ir.clone(),
        })?;
        batch.commit()?;
        let loaded = journal
            .compiled_ir(digest)?
            .ok_or("compiled IR should be readable after batch commit")?;
        check_assert_eq!(loaded.ir, ir);
        Ok(())
    }

    #[test]
    fn decode_rejects_all_zero_bytes() {
        let zeros = [0u8; RECORD_HEADER_BYTES + 64];
        let result = decode_record::<JournalEvent>(
            &zeros,
            MAGIC_JOURNAL_EVENT,
            MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
        );
        assert!(
            result.is_err(),
            "all-zero bytes must be rejected, got {:?}",
            result
        );
    }

    #[test]
    fn decode_rejects_all_ff_bytes() {
        let ff = [0xFFu8; RECORD_HEADER_BYTES + 64];
        let result = decode_record::<JournalEvent>(
            &ff,
            MAGIC_JOURNAL_EVENT,
            MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
        );
        assert!(
            result.is_err(),
            "all-0xFF bytes must be rejected, got {:?}",
            result
        );
    }

    #[test]
    fn decode_rejects_valid_header_with_corrupt_payload() -> crate::test_assertions::TestResult {
        let event = JournalEvent::RunAccepted {
            run: RunId::new(1),
            seq: EventSeq::new(0),
            workflow: WorkflowDigest::from_bytes([0x42; DIGEST_BYTES]),
        };
        let bytes = encode_record(
            MAGIC_JOURNAL_EVENT,
            RecordKind::RunAccepted,
            0,
            &event,
            MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
        )?;

        let mut corrupt = bytes;
        for byte in corrupt.iter_mut().skip(RECORD_HEADER_BYTES) {
            *byte = byte.wrapping_add(1);
        }
        let result = decode_record::<JournalEvent>(
            &corrupt,
            MAGIC_JOURNAL_EVENT,
            MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
        );
        check_condition!(
            matches!(result, Err(JournalError::PayloadDigestMismatch)),
            "corrupt payload must yield PayloadDigestMismatch, got {:?}",
            result
        );
        Ok(())
    }

    #[test]
    fn decode_rejects_valid_postcard_with_wrong_magic_before_deserialization()
    -> crate::test_assertions::TestResult {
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

        let result =
            decode_record::<JournalEvent>(&bytes, MAGIC_BLOB, MAX_JOURNAL_EVENT_PAYLOAD_BYTES);
        check_condition!(
            matches!(result, Err(JournalError::BadMagic { .. })),
            "wrong magic must fail at BadMagic before postcard decode, got {:?}",
            result
        );
        Ok(())
    }

    #[test]
    fn event_seq_overflow_rejected() {
        let seq = EventSeq::new(u64::MAX);
        let result = crate::codec::next_seq(seq);
        assert!(
            matches!(result, Err(JournalError::SequenceOverflow)),
            "u64::MAX + 1 must yield SequenceOverflow, got {:?}",
            result
        );
    }

    #[test]
    fn encode_rejects_payload_at_boundary_with_small_max() {
        let event = JournalEvent::RunCancelled {
            run: RunId::new(1),
            seq: EventSeq::new(0),
            attempt: 1,
            reason: None,
        };
        let result = encode_record(MAGIC_JOURNAL_EVENT, RecordKind::RunCancelled, 0, &event, 0);
        assert!(
            matches!(result, Err(JournalError::PayloadTooLarge { .. })),
            "non-empty payload with max=0 must yield PayloadTooLarge, got {:?}",
            result
        );
    }

    #[test]
    fn header_decode_rejects_oversized_declared_payload() -> crate::test_assertions::TestResult {
        let payload = b"test";
        let mut header = encode_record_header(
            MAGIC_JOURNAL_EVENT,
            RecordKind::RunCancelled,
            0,
            payload,
            1024,
        )?;

        let huge_len: u32 = 0xFFFF_FFFF_u32;
        let len_bytes = huge_len.to_le_bytes();
        header
            .get_mut(12..16)
            .ok_or("payload_len field")?
            .copy_from_slice(&len_bytes);

        let checksum = crc32c::crc32c(&header[..CRC_OFFSET]);
        header
            .get_mut(CRC_OFFSET..CRC_OFFSET + 4)
            .ok_or("crc field")?
            .copy_from_slice(&checksum.to_le_bytes());

        let result = decode_record_header(&header, MAGIC_JOURNAL_EVENT, 1024);
        check_condition!(
            matches!(result, Err(JournalError::PayloadTooLarge { .. })),
            "huge payload_len must yield PayloadTooLarge, got {:?}",
            result
        );
        Ok(())
    }

    #[test]
    fn header_decode_rejects_wrong_header_len() -> crate::test_assertions::TestResult {
        let payload = b"test";
        let mut header = encode_record_header(
            MAGIC_JOURNAL_EVENT,
            RecordKind::RunCancelled,
            0,
            payload,
            1024,
        )?;

        let wrong_len: u32 = 59;
        let len_bytes = wrong_len.to_le_bytes();
        header
            .get_mut(8..12)
            .ok_or("header_len field")?
            .copy_from_slice(&len_bytes);

        let checksum = crc32c::crc32c(&header[..CRC_OFFSET]);
        header
            .get_mut(CRC_OFFSET..CRC_OFFSET + 4)
            .ok_or("crc field")?
            .copy_from_slice(&checksum.to_le_bytes());

        let result = decode_record_header(&header, MAGIC_JOURNAL_EVENT, 1024);
        check_condition!(
            matches!(result, Err(JournalError::HeaderLengthMismatch { .. })),
            "wrong header_len must yield HeaderLengthMismatch, got {:?}",
            result
        );
        Ok(())
    }

    #[test]
    fn decode_rejects_header_only_when_payload_declared() -> crate::test_assertions::TestResult {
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

        let truncated = bytes
            .get(..RECORD_HEADER_BYTES)
            .ok_or("bytes fixture index out of range")?;
        let result = decode_record::<JournalEvent>(
            truncated,
            MAGIC_JOURNAL_EVENT,
            MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
        );
        check_condition!(
            matches!(result, Err(JournalError::UnexpectedEof)),
            "truncated record must yield UnexpectedEof, got {:?}",
            result
        );
        Ok(())
    }

    #[test]
    fn decode_rejects_one_byte_short_of_header() {
        let short = [0xAAu8; RECORD_HEADER_BYTES - 1];
        let result = decode_record::<JournalEvent>(
            &short,
            MAGIC_JOURNAL_EVENT,
            MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
        );
        assert!(
            matches!(result, Err(JournalError::UnexpectedEof)),
            "one byte short must yield UnexpectedEof, got {:?}",
            result
        );
    }

    #[test]
    fn events_for_run_returns_empty_for_unrelated_run() -> crate::test_assertions::TestResult {
        let (_temp, journal) = temp_journal()?;
        let run_a = RunId::new(100);
        let run_b = RunId::new(200);

        let event = JournalEvent::RunAccepted {
            run: run_a,
            seq: EventSeq::new(0),
            workflow: WorkflowDigest::from_bytes([0; DIGEST_BYTES]),
        };
        journal.append_strict(&event)?;

        let events_b = journal.events_for_run(run_b)?;
        check_condition!(
            events_b.is_empty(),
            "run B should have zero events from run A"
        );
        Ok(())
    }

    #[test]
    fn append_succeeds_for_different_run_same_seq() -> crate::test_assertions::TestResult {
        let (_temp, journal) = temp_journal()?;
        let run_a = RunId::new(100);
        let run_b = RunId::new(200);

        let event_a = JournalEvent::RunAccepted {
            run: run_a,
            seq: EventSeq::new(0),
            workflow: WorkflowDigest::from_bytes([0; DIGEST_BYTES]),
        };
        journal.append_strict(&event_a)?;

        let event_b = JournalEvent::RunAccepted {
            run: run_b,
            seq: EventSeq::new(0),
            workflow: WorkflowDigest::from_bytes([0; DIGEST_BYTES]),
        };
        let result = journal.append_strict(&event_b);
        check_condition!(
            result.is_ok(),
            "different run with same seq should succeed (key includes run), got {:?}",
            result
        );
        Ok(())
    }

    #[test]
    fn decode_rejects_future_schema_version_in_full_record() -> crate::test_assertions::TestResult {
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

        let future_version = CURRENT_SCHEMA_VERSION.saturating_add(1);
        let version_bytes = future_version.to_le_bytes();
        bytes
            .get_mut(4..6)
            .ok_or("schema version field")?
            .copy_from_slice(&version_bytes);

        let checksum = crc32c::crc32c(
            bytes
                .get(..CRC_OFFSET)
                .ok_or("bytes fixture index out of range")?,
        );
        let crc_bytes = checksum.to_le_bytes();
        bytes
            .get_mut(CRC_OFFSET..CRC_OFFSET + 4)
            .ok_or("crc field")?
            .copy_from_slice(&crc_bytes);

        let result = decode_record::<JournalEvent>(
            &bytes,
            MAGIC_JOURNAL_EVENT,
            MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
        );
        check_condition!(
            matches!(result, Err(JournalError::UnsupportedSchemaVersion { .. })),
            "future schema must yield UnsupportedSchemaVersion, got {:?}",
            result
        );
        Ok(())
    }

    #[test]
    fn encode_rejects_kind_family_mismatch_workflow_in_journal() {
        let record = WorkflowSourceRecord {
            digest: WorkflowDigest::from_bytes([0; DIGEST_BYTES]),
            source: vec![1],
        };
        let result = encode_record(
            MAGIC_JOURNAL_EVENT,
            RecordKind::WorkflowSource,
            0,
            &record,
            128,
        );
        assert!(
            matches!(result, Err(JournalError::RecordKindFamilyMismatch { .. })),
            "kind family mismatch should be rejected, got {result:?}"
        );
    }

    #[test]
    fn encode_rejects_kind_family_mismatch_blob_in_snapshot() {
        let event = JournalEvent::RunCancelled {
            run: RunId::new(1),
            seq: EventSeq::new(0),
            attempt: 1,
            reason: None,
        };
        let result = encode_record(MAGIC_SNAPSHOT, RecordKind::Blob, 0, &event, MAX_BLOB_BYTES);
        assert!(
            matches!(result, Err(JournalError::RecordKindFamilyMismatch { .. })),
            "blob kind in snapshot magic must be rejected, got {result:?}"
        );
    }

    #[test]
    fn crc_single_bit_flip_detected() -> crate::test_assertions::TestResult {
        let event = JournalEvent::RunAccepted {
            run: RunId::new(1),
            seq: EventSeq::new(0),
            workflow: WorkflowDigest::from_bytes([0xAA; DIGEST_BYTES]),
        };
        let mut bytes = encode_record(
            MAGIC_JOURNAL_EVENT,
            RecordKind::RunAccepted,
            0,
            &event,
            MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
        )?;

        if let Some(byte) = bytes.get_mut(CRC_OFFSET) {
            *byte ^= 0x01;
        }
        let result = decode_record::<JournalEvent>(
            &bytes,
            MAGIC_JOURNAL_EVENT,
            MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
        );
        check_condition!(
            matches!(result, Err(JournalError::HeaderChecksumMismatch)),
            "CRC bit flip must yield HeaderChecksumMismatch, got {:?}",
            result
        );
        Ok(())
    }

    #[test]
    fn magic_tampering_detected_via_crc() -> crate::test_assertions::TestResult {
        let event = JournalEvent::RunAccepted {
            run: RunId::new(1),
            seq: EventSeq::new(0),
            workflow: WorkflowDigest::from_bytes([0x55; DIGEST_BYTES]),
        };
        let mut bytes = encode_record(
            MAGIC_JOURNAL_EVENT,
            RecordKind::RunAccepted,
            0,
            &event,
            MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
        )?;

        if let Some(byte) = bytes.get_mut(0) {
            *byte ^= 0x01;
        }
        let result = decode_record::<JournalEvent>(
            &bytes,
            MAGIC_JOURNAL_EVENT,
            MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
        );
        check_condition!(
            matches!(
                result,
                Err(JournalError::BadMagic { .. } | JournalError::HeaderChecksumMismatch)
            ),
            "tampered magic must be detected, got {:?}",
            result
        );
        Ok(())
    }

    #[test]
    fn verify_digest_match_accepts_correct() {
        let payload = b"hello world";
        let digest: [u8; DIGEST_BYTES] = blake3::hash(payload).into();
        let result = verify_digest_match(payload, digest);
        assert!(result.is_ok(), "correct digest should pass verification");
    }

    #[test]
    fn verify_digest_match_rejects_wrong() {
        let payload = b"hello world";
        let wrong_digest: [u8; DIGEST_BYTES] = blake3::hash(b"something else").into();
        let result = verify_digest_match(payload, wrong_digest);
        assert!(
            matches!(result, Err(JournalError::PayloadDigestMismatch)),
            "wrong digest must yield PayloadDigestMismatch, got {:?}",
            result
        );
    }

    #[test]
    fn verify_digest_match_rejects_empty_payload_with_nonzero_digest() {
        let empty: &[u8] = b"";
        let nonzero_digest: [u8; DIGEST_BYTES] = [0xAA; DIGEST_BYTES];
        let result = verify_digest_match(empty, nonzero_digest);
        assert!(
            matches!(result, Err(JournalError::PayloadDigestMismatch)),
            "empty payload with non-zero digest must be rejected, got {:?}",
            result
        );
    }

    #[test]
    fn batch_cannot_persist_forged_workflow_source() -> crate::test_assertions::TestResult {
        let (_temp, journal) = temp_journal()?;
        let forged_digest = WorkflowDigest::from_bytes([0xBA; 32]);
        let record = WorkflowSourceRecord {
            digest: forged_digest,
            source: b"attacker content".to_vec(),
        };
        let mut batch = journal.batch();
        let result = batch.put_workflow_source(&record);
        check_condition!(
            matches!(result, Err(JournalError::PayloadDigestMismatch)),
            "batch must reject forged workflow source digest, got {:?}",
            result
        );
        Ok(())
    }

    #[test]
    fn batch_cannot_persist_forged_blob() -> crate::test_assertions::TestResult {
        let (_temp, journal) = temp_journal()?;
        let record = BlobRecord {
            digest: [0xCC; 32],
            bytes: b"attacker blob".to_vec(),
        };
        let mut batch = journal.batch();
        let result = batch.put_blob(&record);
        check_condition!(
            matches!(result, Err(JournalError::PayloadDigestMismatch)),
            "batch must reject forged blob digest, got {:?}",
            result
        );
        Ok(())
    }

    #[test]
    fn batch_with_correct_digests_commits_successfully() -> crate::test_assertions::TestResult {
        let (_temp, journal) = temp_journal()?;
        let source = b"legit source".to_vec();
        let source_digest = WorkflowDigest::from_bytes(blake3::hash(&source).into());
        let blob_bytes = b"legit blob".to_vec();
        let blob_digest: [u8; DIGEST_BYTES] = blake3::hash(&blob_bytes).into();

        let mut batch = journal.batch();
        batch.put_workflow_source(&WorkflowSourceRecord {
            digest: source_digest,
            source: source.clone(),
        })?;
        batch.put_blob(&BlobRecord {
            digest: blob_digest,
            bytes: blob_bytes.clone(),
        })?;
        batch.commit()?;

        let loaded_source = journal
            .workflow_source(source_digest)?
            .ok_or("record should exist")?;
        check_assert_eq!(loaded_source.source, source);

        let loaded_blob = journal.blob(blob_digest)?.ok_or("record should exist")?;
        check_assert_eq!(loaded_blob.bytes, blob_bytes);
        Ok(())
    }

    #[test]
    fn round_trip_preserves_record_integrity() -> crate::test_assertions::TestResult {
        let event = JournalEvent::SlotWrittenEvent {
            run: RunId::new(42),
            seq: EventSeq::new(7),
            slot: SlotIdx::new(3),
            value: Some(vec![0xDE, 0xAD]),
            extra: None,
            attempt: 1,
        };
        let original = encode_record(
            MAGIC_JOURNAL_EVENT,
            RecordKind::SlotWritten,
            7,
            &event,
            MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
        )?;

        let (envelope, decoded) = decode_record::<JournalEvent>(
            &original,
            MAGIC_JOURNAL_EVENT,
            MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
        )?;

        let reencoded = encode_record(
            envelope.magic,
            RecordKind::SlotWritten,
            envelope.sequence,
            &decoded,
            MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
        )?;

        check_assert_eq!(
            original,
            reencoded,
            "round-trip encode/decode must produce identical bytes"
        );
        Ok(())
    }

    #[test]
    fn zero_payload_len_with_bytes_rejects_trailing_bytes() -> crate::test_assertions::TestResult {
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

        let zero_len: [u8; 4] = 0u32.to_le_bytes();
        bytes
            .get_mut(12..16)
            .ok_or("payload_len field")?
            .copy_from_slice(&zero_len);

        let checksum = crc32c::crc32c(
            bytes
                .get(..CRC_OFFSET)
                .ok_or("bytes fixture index out of range")?,
        );
        bytes
            .get_mut(CRC_OFFSET..CRC_OFFSET + 4)
            .ok_or("crc field")?
            .copy_from_slice(&checksum.to_le_bytes());

        let result = decode_record::<JournalEvent>(
            &bytes,
            MAGIC_JOURNAL_EVENT,
            MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
        );
        check_condition!(
            matches!(
                result,
                Err(JournalError::PostcardDecodeFailed(
                    postcard::Error::DeserializeBadEncoding
                ))
            ),
            "zero payload_len with trailing bytes must fail, got {:?}",
            result
        );
        Ok(())
    }

    #[test]
    fn all_zero_digest_rejects_nonempty_content() {
        let content = b"some content that definitely won't hash to zeros";
        let zero_digest: [u8; DIGEST_BYTES] = [0; DIGEST_BYTES];
        let result = verify_digest_match(content, zero_digest);
        assert!(
            matches!(result, Err(JournalError::PayloadDigestMismatch)),
            "all-zero digest must reject nonempty content, got {:?}",
            result
        );
    }

    #[test]
    fn journal_event_respects_max_payload() -> crate::test_assertions::TestResult {
        let big_value = vec![0xFFu8; usize::try_from(MAX_JOURNAL_EVENT_PAYLOAD_BYTES)?];
        let event = JournalEvent::SlotWrittenEvent {
            run: RunId::new(1),
            seq: EventSeq::new(0),
            slot: SlotIdx::new(0),
            value: Some(big_value),
            extra: None,
            attempt: 1,
        };
        let result = encode_record(
            MAGIC_JOURNAL_EVENT,
            RecordKind::SlotWritten,
            0,
            &event,
            MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
        );
        check_condition!(
            matches!(result, Err(JournalError::PayloadTooLarge { .. })),
            "oversized journal event must yield PayloadTooLarge, got {:?}",
            result
        );
        Ok(())
    }

    #[test]
    fn second_journal_open_on_same_path_is_prevented_by_process_lock()
    -> crate::test_assertions::TestResult {
        let temp = tempfile::tempdir()?;
        let _journal1 = FjallJournal::open(temp.path(), None)?;
        let result = FjallJournal::open(temp.path(), None);
        check_condition!(
            result.is_err(),
            "second open on same path must fail due to process lock"
        );
        Ok(())
    }

    #[test]
    fn process_lock_file_created_with_holder_pid() -> crate::test_assertions::TestResult {
        let temp = tempfile::tempdir()?;
        let _journal = FjallJournal::open(temp.path(), None)?;
        let lock_path = temp.path().join(".process.lock");
        check_condition!(lock_path.exists(), ".process.lock must exist after open");
        let contents = std::fs::read_to_string(&lock_path)?;
        let pid: u32 = contents.trim().parse()?;
        check_assert_eq!(
            pid,
            std::process::id(),
            "lock file should contain current process PID"
        );
        Ok(())
    }

    #[test]
    fn lock_releases_on_journal_drop() -> crate::test_assertions::TestResult {
        let temp = tempfile::tempdir()?;
        {
            let _journal1 = FjallJournal::open(temp.path(), None)?;
        }
        let result = FjallJournal::open(temp.path(), None);
        check_condition!(
            result.is_ok(),
            "re-open after drop must succeed because lock was released"
        );
        Ok(())
    }

    #[test]
    fn no_keyspace_created_when_lock_fails() -> crate::test_assertions::TestResult {
        let temp = tempfile::tempdir()?;
        let _journal1 = FjallJournal::open(temp.path(), None)?;

        let before_count = std::fs::read_dir(temp.path())?.count();

        let result = FjallJournal::open(temp.path(), None);
        check_condition!(result.is_err(), "second open must fail");

        let after_count = std::fs::read_dir(temp.path())?.count();

        check_assert_eq!(
            before_count,
            after_count,
            "no new files should be created when lock acquisition fails"
        );
        Ok(())
    }

    #[test]
    fn compiled_artifact_magic_rejects_workflow_source_kind() {
        let record = WorkflowSourceRecord {
            digest: WorkflowDigest::from_bytes([0; DIGEST_BYTES]),
            source: vec![],
        };
        let result = encode_record(
            MAGIC_COMPILED_ARTIFACT,
            RecordKind::WorkflowSource,
            0,
            &record,
            MAX_WORKFLOW_SOURCE_BYTES,
        );
        assert!(
            matches!(result, Err(JournalError::RecordKindFamilyMismatch { .. })),
            "compiled artifact magic must reject workflow source kind, got {result:?}"
        );
    }

    #[test]
    fn index_magic_rejects_event_kind() {
        let event = JournalEvent::RunAccepted {
            run: RunId::new(1),
            seq: EventSeq::new(0),
            workflow: WorkflowDigest::from_bytes([0; DIGEST_BYTES]),
        };
        let result = encode_record(
            MAGIC_INDEX_RECORD,
            RecordKind::RunAccepted,
            0,
            &event,
            MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
        );
        assert!(
            matches!(result, Err(JournalError::RecordKindFamilyMismatch { .. })),
            "index magic must reject event kind, got {result:?}"
        );
    }
}
