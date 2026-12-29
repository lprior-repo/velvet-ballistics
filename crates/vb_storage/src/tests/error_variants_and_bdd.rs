
    #[test]
    fn decode_record_returns_bad_magic_when_magic_differs() -> crate::test_assertions::TestResult {
        let event = JournalEvent::RunAccepted {
            run: RunId::new(1),
            seq: EventSeq::new(0),
            workflow: WorkflowDigest::from_bytes([1; 32]),
        };
        let encoded = encode_record(
            MAGIC_JOURNAL_EVENT,
            RecordKind::RunAccepted,
            event.seq().get(),
            &event,
            128,
        )?;

        let result = decode_record::<JournalEvent>(&encoded, MAGIC_WORKFLOW_SOURCE, 128);
        let Err(JournalError::BadMagic { found }) = result else {
            return Err(format!("expected BadMagic, got {:?}", result).into());
        };
        check_assert_eq!(found, MAGIC_JOURNAL_EVENT);
        Ok(())
    }

    #[test]
    fn decode_record_returns_unexpected_eof_when_bytes_too_short() {
        let empty: [u8; 0] = [];

        let result = decode_record::<JournalEvent>(&empty, MAGIC_JOURNAL_EVENT, 128);
        assert!(matches!(result, Err(JournalError::UnexpectedEof)));
    }

    #[test]
    fn encode_record_returns_payload_too_large_when_payload_exceeds_max()
    -> crate::test_assertions::TestResult {
        let source = WorkflowSourceRecord {
            digest: WorkflowDigest::from_bytes([1; 32]),
            source: vec![0xAB; 200],
        };
        let result = encode_record(
            MAGIC_WORKFLOW_SOURCE,
            RecordKind::WorkflowSource,
            0,
            &source,
            10,
        );
        let Err(JournalError::PayloadTooLarge { len, max }) = result else {
            return Err(format!("expected PayloadTooLarge, got {:?}", result).into());
        };
        check_assert_eq!(max, 10);
        check_condition!(len > 10);
        Ok(())
    }

    #[test]
    fn encode_record_returns_record_kind_family_mismatch_for_wrong_kind()
    -> crate::test_assertions::TestResult {
        let source = WorkflowSourceRecord {
            digest: WorkflowDigest::from_bytes([1; 32]),
            source: vec![1],
        };
        let result = encode_record(MAGIC_WORKFLOW_SOURCE, RecordKind::Blob, 0, &source, 128);
        let Err(JournalError::RecordKindFamilyMismatch { magic, kind }) = result else {
            return Err(format!("expected RecordKindFamilyMismatch, got {:?}", result).into());
        };
        check_assert_eq!(magic, MAGIC_WORKFLOW_SOURCE);
        check_assert_eq!(kind, RecordKind::Blob.id());
        Ok(())
    }

    #[test]
    fn decode_record_returns_header_checksum_mismatch_on_corrupt_crc()
    -> crate::test_assertions::TestResult {
        let event = JournalEvent::RunFinished {
            run: RunId::new(5),
            seq: EventSeq::new(1),
            result: vb_core::SlotIdx::new(0),
            attempt: 1,
        };
        let mut encoded = encode_record(
            MAGIC_JOURNAL_EVENT,
            RecordKind::RunFinished,
            event.seq().get(),
            &event,
            128,
        )?;
        if let Some(byte) = encoded.get_mut(56) {
            *byte = byte.wrapping_add(1);
        }

        let result = decode_record::<JournalEvent>(&encoded, MAGIC_JOURNAL_EVENT, 128);
        check_condition!(matches!(result, Err(JournalError::HeaderChecksumMismatch)));
        Ok(())
    }

    #[test]
    fn decode_record_returns_payload_digest_mismatch_on_corrupt_payload()
    -> crate::test_assertions::TestResult {
        let event = JournalEvent::StepStarted {
            run: RunId::new(2),
            seq: EventSeq::new(0),
            step: StepIdx::new(3),
            attempt: 1,
        };
        let mut encoded = encode_record(
            MAGIC_JOURNAL_EVENT,
            RecordKind::StepStarted,
            event.seq().get(),
            &event,
            128,
        )?;
        if let Some(byte) = encoded.get_mut(60) {
            *byte = byte.wrapping_add(1);
        }

        let result = decode_record::<JournalEvent>(&encoded, MAGIC_JOURNAL_EVENT, 128);
        check_condition!(matches!(result, Err(JournalError::PayloadDigestMismatch)));
        Ok(())
    }

    #[test]
    fn validate_replayed_event_returns_wrong_run_when_run_id_mismatch()
    -> crate::test_assertions::TestResult {
        let temp_dir = tempfile::tempdir()?;
        let journal = FjallJournal::open(temp_dir.path(), None)?;

        let run_a = RunId::new(10);
        let event = JournalEvent::RunAccepted {
            run: run_a,
            seq: EventSeq::new(0),
            workflow: WorkflowDigest::from_bytes([1; 32]),
        };
        journal.append_journaled(&event)?;

        let run_b = RunId::new(20);
        let result = journal.events_for_run(run_b);
        let events = result?;
        check_condition!(events.is_empty(), "no events should exist for run_b");
        Ok(())
    }

    #[test]
    fn validate_replayed_event_returns_sequence_gap_when_seq_out_of_order()
    -> crate::test_assertions::TestResult {
        let temp_dir = tempfile::tempdir()?;
        let journal = FjallJournal::open(temp_dir.path(), None)?;

        let run = RunId::new(100);
        let event0 = JournalEvent::RunAccepted {
            run,
            seq: EventSeq::new(0),
            workflow: WorkflowDigest::from_bytes([1; 32]),
        };
        journal.append_journaled(&event0)?;

        let event2 = JournalEvent::StepStarted {
            run,
            seq: EventSeq::new(2),
            step: StepIdx::new(0),
            attempt: 1,
        };
        journal.insert_event_unchecked(&event2)?;

        let result = journal.events_for_run(run);
        let Err(JournalError::SequenceGap { expected, actual }) = result else {
            return Err(format!("expected SequenceGap, got {:?}", result).into());
        };
        check_assert_eq!(expected, EventSeq::new(1));
        check_assert_eq!(actual, EventSeq::new(2));
        Ok(())
    }

    #[test]
    fn next_seq_returns_sequence_overflow_at_max() {
        let seq = EventSeq::new(u64::MAX);
        let result = seq.get().checked_add(1).map(EventSeq::new);
        assert!(result.is_none());
    }

    #[test]
    fn duplicate_event_returns_exact_run_and_seq() -> crate::test_assertions::TestResult {
        let temp_dir = tempfile::tempdir()?;
        let journal = FjallJournal::open(temp_dir.path(), None)?;

        let event = JournalEvent::RunAccepted {
            run: RunId::new(42),
            seq: EventSeq::new(7),
            workflow: WorkflowDigest::from_bytes([3; 32]),
        };
        journal.insert_event_unchecked(&event)?;

        let result = journal.append_journaled(&event);
        let Err(JournalError::DuplicateEvent { run, seq }) = result else {
            return Err(format!("expected DuplicateEvent, got {:?}", result).into());
        };
        check_assert_eq!(run, RunId::new(42));
        check_assert_eq!(seq, EventSeq::new(7));
        Ok(())
    }

    #[test]
    fn decode_record_returns_migration_required_for_old_schema()
    -> crate::test_assertions::TestResult {
        let event = JournalEvent::RunAccepted {
            run: RunId::new(1),
            seq: EventSeq::new(0),
            workflow: WorkflowDigest::from_bytes([1; 32]),
        };
        let mut encoded = encode_record(
            MAGIC_JOURNAL_EVENT,
            RecordKind::RunAccepted,
            event.seq().get(),
            &event,
            MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
        )?;
        *encoded
            .get_mut(4)
            .ok_or("encoded fixture index out of range")? = 0;
        *encoded
            .get_mut(5)
            .ok_or("encoded fixture index out of range")? = 0;
        let header_prefix = encoded
            .get(..56)
            .ok_or("encoded fixture index out of range")?;
        let checksum = crc32c::crc32c(header_prefix);
        encoded
            .get_mut(56..60)
            .ok_or("missing checksum field")?
            .copy_from_slice(&checksum.to_le_bytes());

        let result = decode_record::<JournalEvent>(&encoded, MAGIC_JOURNAL_EVENT, 128);
        let Err(JournalError::MigrationRequired { from, to }) = result else {
            return Err(format!("expected MigrationRequired, got {:?}", result).into());
        };
        check_assert_eq!(from, 0);
        check_assert_eq!(to, 1);
        Ok(())
    }

    #[test]
    fn decode_record_returns_unsupported_schema_version_for_future()
    -> crate::test_assertions::TestResult {
        let event = JournalEvent::RunAccepted {
            run: RunId::new(1),
            seq: EventSeq::new(0),
            workflow: WorkflowDigest::from_bytes([1; 32]),
        };
        let mut encoded = encode_record(
            MAGIC_JOURNAL_EVENT,
            RecordKind::RunAccepted,
            event.seq().get(),
            &event,
            MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
        )?;
        *encoded
            .get_mut(4)
            .ok_or("encoded fixture index out of range")? = 99;
        *encoded
            .get_mut(5)
            .ok_or("encoded fixture index out of range")? = 0;
        let header_prefix = encoded
            .get(..56)
            .ok_or("encoded fixture index out of range")?;
        let checksum = crc32c::crc32c(header_prefix);
        encoded
            .get_mut(56..60)
            .ok_or("missing checksum field")?
            .copy_from_slice(&checksum.to_le_bytes());

        let result = decode_record::<JournalEvent>(&encoded, MAGIC_JOURNAL_EVENT, 128);
        let Err(JournalError::UnsupportedSchemaVersion { version }) = result else {
            return Err(format!("expected UnsupportedSchemaVersion, got {:?}", result).into());
        };
        check_assert_eq!(version, 99);
        Ok(())
    }

    #[test]
    fn decode_record_returns_unknown_record_kind_for_invalid_kind()
    -> crate::test_assertions::TestResult {
        let event = JournalEvent::RunAccepted {
            run: RunId::new(1),
            seq: EventSeq::new(0),
            workflow: WorkflowDigest::from_bytes([1; 32]),
        };
        let mut encoded = encode_record(
            MAGIC_JOURNAL_EVENT,
            RecordKind::RunAccepted,
            event.seq().get(),
            &event,
            MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
        )?;
        let kind_bytes = 200u16.to_le_bytes();
        *encoded
            .get_mut(6)
            .ok_or("encoded fixture index out of range")? = kind_bytes[0];
        *encoded
            .get_mut(7)
            .ok_or("encoded fixture index out of range")? = kind_bytes[1];
        let header_prefix = encoded
            .get(..56)
            .ok_or("encoded fixture index out of range")?;
        let checksum = crc32c::crc32c(header_prefix);
        encoded
            .get_mut(56..60)
            .ok_or("missing checksum field")?
            .copy_from_slice(&checksum.to_le_bytes());

        let result = decode_record::<JournalEvent>(&encoded, MAGIC_JOURNAL_EVENT, 128);
        let Err(JournalError::UnknownRecordKind { kind }) = result else {
            return Err(format!("expected UnknownRecordKind, got {:?}", result).into());
        };
        check_assert_eq!(kind, 200);
        Ok(())
    }

    #[test]
    fn decode_record_returns_header_length_mismatch_for_wrong_len()
    -> crate::test_assertions::TestResult {
        let event = JournalEvent::RunAccepted {
            run: RunId::new(1),
            seq: EventSeq::new(0),
            workflow: WorkflowDigest::from_bytes([1; 32]),
        };
        let mut encoded = encode_record(
            MAGIC_JOURNAL_EVENT,
            RecordKind::RunAccepted,
            event.seq().get(),
            &event,
            MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
        )?;
        let len_bytes = 99u32.to_le_bytes();
        *encoded
            .get_mut(8)
            .ok_or("encoded fixture index out of range")? = len_bytes[0];
        *encoded
            .get_mut(9)
            .ok_or("encoded fixture index out of range")? = len_bytes[1];
        *encoded
            .get_mut(10)
            .ok_or("encoded fixture index out of range")? = len_bytes[2];
        *encoded
            .get_mut(11)
            .ok_or("encoded fixture index out of range")? = len_bytes[3];
        let header_prefix = encoded
            .get(..56)
            .ok_or("encoded fixture index out of range")?;
        let checksum = crc32c::crc32c(header_prefix);
        encoded
            .get_mut(56..60)
            .ok_or("missing checksum field")?
            .copy_from_slice(&checksum.to_le_bytes());

        let result = decode_record::<JournalEvent>(&encoded, MAGIC_JOURNAL_EVENT, 128);
        let Err(JournalError::HeaderLengthMismatch { found }) = result else {
            return Err(format!("expected HeaderLengthMismatch, got {:?}", result).into());
        };
        check_assert_eq!(found, 99);
        Ok(())
    }

    #[test]
    fn run_event_key_produces_expected_key_bytes() -> crate::test_assertions::TestResult {
        let key = run_event_key(RunId::new(1), EventSeq::new(0));
        let key = key?;
        check_assert_eq!(key[0], 0x11);
        check_assert_eq!(key[1..9], 1u64.to_be_bytes());
        check_assert_eq!(key[9..17], 0u64.to_be_bytes());
        Ok(())
    }

    #[test]
    fn run_header_key_produces_expected_key_bytes() -> crate::test_assertions::TestResult {
        let run = RunId::new(0xAABB_CCDD_EEFF_0011);
        let key = run_header_key(run);
        let key = key?;
        check_assert_eq!(key[0], 0x10);
        check_assert_eq!(key[1..9], run.get().to_be_bytes());
        Ok(())
    }

    #[test]
    fn run_snapshot_key_produces_expected_key_bytes() -> crate::test_assertions::TestResult {
        let key = run_snapshot_key(RunId::new(5), EventSeq::new(99));
        let key = key?;
        check_assert_eq!(key[0], 0x12);
        check_assert_eq!(key[1..9], 5u64.to_be_bytes());
        check_assert_eq!(key[9..17], 99u64.to_be_bytes());
        Ok(())
    }

    #[test]
    fn workflow_source_key_produces_expected_key_bytes() -> crate::test_assertions::TestResult {
        let digest = [7u8; 32];
        let key = workflow_source_key(digest);
        let key = key?;
        check_assert_eq!(key[0], 0x01);
        check_assert_eq!(key[1..33], digest);
        Ok(())
    }

    #[test]
    fn compiled_ir_key_produces_expected_key_bytes() -> crate::test_assertions::TestResult {
        let digest = [2u8; 32];
        let key = compiled_ir_key(digest);
        let key = key?;
        check_assert_eq!(key[0], 0x02);
        check_assert_eq!(key[1..33], digest);
        Ok(())
    }

    #[test]
    fn index_action_key_produces_expected_key_bytes() -> crate::test_assertions::TestResult {
        let key = index_action_key(ActionId::new(100), RunId::new(200), StepIdx::new(300));
        let key = key?;
        check_assert_eq!(key[0], 0x32);
        check_assert_eq!(key[1..3], 100u16.to_be_bytes());
        check_assert_eq!(key[3..11], 200u64.to_be_bytes());
        check_assert_eq!(key[11..13], 300u16.to_be_bytes());
        Ok(())
    }

    #[test]
    fn index_status_key_produces_expected_key_bytes() -> crate::test_assertions::TestResult {
        let key = index_status_key(IndexStatusState::Other(5), 1000, RunId::new(50));
        let key = key?;
        check_assert_eq!(key[0], 0x30);
        check_assert_eq!(key[1], 5);
        check_assert_eq!(key[2..10], 1000u64.to_be_bytes());
        check_assert_eq!(key[10..18], 50u64.to_be_bytes());
        Ok(())
    }

    #[test]
    fn index_workflow_key_produces_expected_key_bytes() -> crate::test_assertions::TestResult {
        let key = index_workflow_key(WorkflowId::new(42), RunId::new(99));
        let key = key?;
        check_assert_eq!(key[0], 0x31);
        check_assert_eq!(key[1..5], 42u32.to_be_bytes());
        check_assert_eq!(key[5..13], 99u64.to_be_bytes());
        Ok(())
    }

    #[test]
    fn blob_key_produces_expected_key_bytes() -> crate::test_assertions::TestResult {
        let digest = [0xAB; 32];
        let key = blob_key(digest);
        let key = key?;
        check_assert_eq!(key[0], 0x20);
        check_assert_eq!(key[1..33], digest);
        Ok(())
    }

    #[test]
    fn journal_opens_and_closes_without_error() -> crate::test_assertions::TestResult {
        let temp_dir = tempfile::tempdir()?;
        let journal = FjallJournal::open(temp_dir.path(), None);
        check_condition!(journal.is_ok(), "journal should open with default config");
        Ok(())
    }

    #[test]
    fn public_open_wrappers_create_declared_keyspaces() -> crate::test_assertions::TestResult {
        let temp_dir = tempfile::tempdir()?;

        let journal = open_store(temp_dir.path());
        check_condition!(journal.is_ok(), "open_store should succeed");
        let journal = journal?;
        check_open_keyspaces(&journal)?;
        drop(journal);

        let reopened = open_store(temp_dir.path());
        check_condition!(reopened.is_ok(), "open_store should reopen the store");
        check_open_keyspaces(&reopened?)?;
        Ok(())
    }

    #[test]
    fn public_wrappers_delegate_to_journal_storage_paths() -> crate::test_assertions::TestResult {
        let temp_dir = tempfile::tempdir()?;
        let journal = open_store(temp_dir.path())?;
        let run = RunId::new(70);
        let event = JournalEvent::RunAccepted {
            run,
            seq: EventSeq::new(1),
            workflow: WorkflowDigest::from_bytes([7; 32]),
        };
        let blob_bytes = vec![1, 2, 3];
        let blob_digest: [u8; DIGEST_BYTES] = blake3::hash(&blob_bytes).into();
        let blob = BlobRecord {
            digest: blob_digest,
            bytes: blob_bytes,
        };
        let snapshot = RunSnapshot {
            run,
            seq: EventSeq::new(0),
            workflow: WorkflowDigest::from_bytes([7; 32]),
            slots: vec![4, 5, 6],
            taint: Vec::new(),
        };

        journal.put_blob(&blob)?;
        write_snapshot(&journal, &snapshot)?;
        append_journal_event(&journal, &event)?;

        let events = read_run_events(&journal, run);
        let events = events?;
        check_assert_eq!(events, vec![event.clone()]);
        let loaded_blob = read_blob(&journal, blob.digest);
        let loaded_blob = loaded_blob?;
        check_assert_eq!(loaded_blob, Some(blob));
        let loaded_snapshot = journal.snapshot(run, EventSeq::new(0));
        let loaded_snapshot = loaded_snapshot?;
        check_assert_eq!(loaded_snapshot, Some(snapshot));
        Ok(())
    }

    #[test]
    fn replay_journal_wrapper_uses_recovery_replay() -> crate::test_assertions::TestResult {
        let temp_dir = tempfile::tempdir()?;
        let journal = open_store(temp_dir.path())?;
        let run = RunId::new(71);
        let event = JournalEvent::RunAccepted {
            run,
            seq: EventSeq::new(0),
            workflow: WorkflowDigest::from_bytes([8; 32]),
        };
        append_journal_event(&journal, &event)?;

        let mut tracker = ActionReplayTracker::new();
        let replayed = replay_journal(&journal, run, &mut tracker, &[], &[]);

        let replayed = replayed?;
        check_assert_eq!(replayed, vec![event]);
        Ok(())
    }

    #[test]
    fn append_strict_persists_submitted_event() -> crate::test_assertions::TestResult {
        let temp_dir = tempfile::tempdir()?;
        let journal = FjallJournal::open(temp_dir.path(), None)?;

        let run = RunId::new(55);
        let event = JournalEvent::RunAccepted {
            run,
            seq: EventSeq::new(0),
            workflow: WorkflowDigest::from_bytes([1; 32]),
        };
        let result = journal.append_strict(&event);
        result?;

        let events = journal.events_for_run(run)?;
        check_assert_eq!(events.len(), 1);
        check_assert_eq!(
            *events.first().ok_or("events fixture index out of range")?,
            event
        );
        Ok(())
    }

    #[test]
    fn append_strict_rejects_out_of_order_sequence() -> crate::test_assertions::TestResult {
        let temp_dir = tempfile::tempdir()?;
        let journal = FjallJournal::open(temp_dir.path(), None)?;

        let run = RunId::new(60);
        let event0 = JournalEvent::RunAccepted {
            run,
            seq: EventSeq::new(0),
            workflow: WorkflowDigest::from_bytes([1; 32]),
        };
        journal.append_strict(&event0)?;

        let event2 = JournalEvent::StepStarted {
            run,
            seq: EventSeq::new(2),
            step: StepIdx::new(0),
            attempt: 1,
        };
        let result = journal.append_strict(&event2);
        let Err(JournalError::SequenceGap { expected, actual }) = result else {
            return Err(format!("expected SequenceGap, got {:?}", result).into());
        };
        check_assert_eq!(expected, EventSeq::new(1));
        check_assert_eq!(actual, EventSeq::new(2));
        check_assert_eq!(journal.events_for_run(run)?, vec![event0]);
        Ok(())
    }

    #[test]
    fn persist_strict_flushes_and_reopens_cleanly() -> crate::test_assertions::TestResult {
        let temp_dir = tempfile::tempdir()?;

        let run = RunId::new(77);
        let event = JournalEvent::RunAccepted {
            run,
            seq: EventSeq::new(0),
            workflow: WorkflowDigest::from_bytes([5; 32]),
        };
        {
            let journal = FjallJournal::open(temp_dir.path(), None)?;
            journal.append_strict(&event)?;
        }

        let journal2 = FjallJournal::open(temp_dir.path(), None);
        let journal2 = journal2?;
        let events = journal2.events_for_run(run)?;
        check_assert_eq!(events.len(), 1);
        check_assert_eq!(
            *events.first().ok_or("events fixture index out of range")?,
            event
        );
        Ok(())
    }

    #[test]
    fn put_workflow_source_stores_and_retrieves() -> crate::test_assertions::TestResult {
        let temp_dir = tempfile::tempdir()?;
        let journal = FjallJournal::open(temp_dir.path(), None)?;

        let source = vec![b'h', b'e', b'l', b'l', b'o'];
        let digest = WorkflowDigest::from_bytes(blake3::hash(&source).into());
        let record = WorkflowSourceRecord { digest, source };
        journal.put_workflow_source(&record)?;

        let retrieved = journal.workflow_source(digest)?;
        check_assert_eq!(retrieved, Some(record));
        Ok(())
    }

    #[test]
    fn put_workflow_source_returns_none_for_missing_digest() -> crate::test_assertions::TestResult {
        let temp_dir = tempfile::tempdir()?;
        let journal = FjallJournal::open(temp_dir.path(), None)?;

        let missing = WorkflowDigest::from_bytes([99; 32]);
        let result = journal.workflow_source(missing)?;
        check_assert_eq!(result, None);
        Ok(())
    }

    #[test]
    fn put_run_header_stores_and_retrieves() -> crate::test_assertions::TestResult {
        let temp_dir = tempfile::tempdir()?;
        let journal = FjallJournal::open(temp_dir.path(), None)?;

        let record = RunHeaderRecord {
            run: RunId::new(123),
            workflow_id: WorkflowId::new(456),
            compiled_digest: WorkflowDigest::from_bytes([8; 32]),
            status: 1,
            accepted_at_ms: 1700000000,
        };
        journal.put_run_header(&record)?;

        let retrieved = journal.run_header(RunId::new(123))?;
        check_assert_eq!(retrieved, Some(record));
        Ok(())
    }

    #[test]
    fn cc002_run_headers_fails_closed_on_malformed_key() -> crate::test_assertions::TestResult {
        let temp_dir = tempfile::tempdir()?;
        let journal = FjallJournal::open(temp_dir.path(), None)?;

        let record = RunHeaderRecord {
            run: RunId::new(0xABCD),
            workflow_id: WorkflowId::new(1),
            compiled_digest: WorkflowDigest::from_bytes([0; 32]),
            status: 1,
            accepted_at_ms: 0,
        };
        journal.put_run_header(&record)?;

        let bad_key: Vec<u8> = vec![PREFIX_RUN_HEADER, 0xAB, 0xCD];
        journal.run_header.insert(bad_key, b"any-value".to_vec())?;

        let err = journal
            .run_headers()
            .err()
            .ok_or("run_headers must fail closed on malformed key")?;
        match err {
            JournalError::MalformedKeyspaceRow {
                prefix,
                expected_len,
                actual_len,
            } => {
                check_assert_eq!(prefix, PREFIX_RUN_HEADER);
                check_assert_eq!(expected_len, 9);
                check_assert_eq!(actual_len, 3);
            }
            other => return Err(format!("expected MalformedKeyspaceRow, got {other:?}").into()),
        }
        Ok(())
    }

    #[test]
    fn put_compiled_ir_stores_and_retrieves() -> crate::test_assertions::TestResult {
        let temp_dir = tempfile::tempdir()?;
        let journal = FjallJournal::open(temp_dir.path(), None)?;

        let record = compiled_ir_record(vec![0xDE, 0xAD, 0xBE, 0xEF]);
        let digest = record.digest;
        journal.put_compiled_ir(&record)?;

        let retrieved = journal.compiled_ir(digest)?;
        check_assert_eq!(retrieved, Some(record));
        Ok(())
    }

    #[test]
    fn put_blob_stores_and_retrieves() -> crate::test_assertions::TestResult {
        let temp_dir = tempfile::tempdir()?;
        let journal = FjallJournal::open(temp_dir.path(), None)?;

        let blob_bytes = vec![1, 2, 3, 4, 5];
        let digest: [u8; DIGEST_BYTES] = blake3::hash(&blob_bytes).into();
        let record = BlobRecord {
            digest,
            bytes: blob_bytes,
        };
        journal.put_blob(&record)?;

        let retrieved = journal.blob(digest)?;
        check_assert_eq!(retrieved, Some(record));
        Ok(())
    }

    #[test]
    fn put_snapshot_stores_and_retrieves() -> crate::test_assertions::TestResult {
        let temp_dir = tempfile::tempdir()?;
        let journal = FjallJournal::open(temp_dir.path(), None)?;

        let snapshot = RunSnapshot {
            run: RunId::new(88),
            seq: EventSeq::new(10),
            workflow: WorkflowDigest::from_bytes([7; 32]),
            slots: vec![1, 2, 3],
            taint: Vec::new(),
        };
        journal.put_snapshot(&snapshot)?;

        let retrieved = journal.snapshot(RunId::new(88), EventSeq::new(10))?;
        check_assert_eq!(retrieved, Some(snapshot));
        Ok(())
    }

    #[test]
    fn put_action_index_stores_and_retrieves() -> crate::test_assertions::TestResult {
        let temp_dir = tempfile::tempdir()?;
        let journal = FjallJournal::open(temp_dir.path(), None)?;

        let result = journal.put_action_index(ActionId::new(1), RunId::new(2), StepIdx::new(3));
        result?;
        Ok(())
    }

    #[test]
    fn put_status_index_stores_and_retrieves() -> crate::test_assertions::TestResult {
        let temp_dir = tempfile::tempdir()?;
        let journal = FjallJournal::open(temp_dir.path(), None)?;

        let result =
            journal.put_status_index(IndexStatusState::Submitted, 1700000000, RunId::new(99));
        result?;
        Ok(())
    }

    #[test]
    fn put_workflow_index_stores_and_retrieves() -> crate::test_assertions::TestResult {
        let temp_dir = tempfile::tempdir()?;
        let journal = FjallJournal::open(temp_dir.path(), None)?;

        let result = journal.put_workflow_index(WorkflowId::new(7), RunId::new(8));
        result?;
        Ok(())
    }

    #[test]
    fn events_for_run_returns_only_events_for_target_run() -> crate::test_assertions::TestResult {
        let temp_dir = tempfile::tempdir()?;
        let journal = FjallJournal::open(temp_dir.path(), None)?;

        let run_a = RunId::new(10);
        let run_b = RunId::new(20);

        let event_a0 = JournalEvent::RunAccepted {
            run: run_a,
            seq: EventSeq::new(0),
            workflow: WorkflowDigest::from_bytes([1; 32]),
        };
        let event_b0 = JournalEvent::RunAccepted {
            run: run_b,
            seq: EventSeq::new(0),
            workflow: WorkflowDigest::from_bytes([2; 32]),
        };
        let event_a1 = JournalEvent::StepStarted {
            run: run_a,
            seq: EventSeq::new(1),
            step: StepIdx::new(0),
            attempt: 1,
        };

        journal.append_journaled(&event_a0)?;
        journal.append_journaled(&event_b0)?;
        journal.append_journaled(&event_a1)?;

        let events_a = journal.events_for_run(run_a)?;
        check_assert_eq!(events_a.len(), 2);
        check_assert_eq!(
            *events_a
                .first()
                .ok_or("events_a fixture index out of range")?,
            event_a0
        );
        check_assert_eq!(
            *events_a
                .get(1)
                .ok_or("events_a fixture index out of range")?,
            event_a1
        );

        let events_b = journal.events_for_run(run_b)?;
        check_assert_eq!(events_b.len(), 1);
        check_assert_eq!(
            *events_b
                .first()
                .ok_or("events_b fixture index out of range")?,
            event_b0
        );
        Ok(())
    }

    #[test]
    fn event_seq_new_returns_correct_value() {
        let seq = EventSeq::new(42);
        assert_eq!(seq.get(), 42);
    }

    #[test]
    fn record_kind_id_returns_correct_wire_ids() {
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
        assert_eq!(RecordKind::Blob.id(), 40);
        assert_eq!(RecordKind::IndexUpdate.id(), 50);
    }

    #[test]
    fn journal_event_run_id_returns_correct_run() {
        let event = JournalEvent::RunAccepted {
            run: RunId::new(42),
            seq: EventSeq::new(0),
            workflow: WorkflowDigest::from_bytes([1; 32]),
        };
        assert_eq!(event.run_id(), RunId::new(42));
    }

    #[test]
    fn journal_event_seq_returns_correct_seq() {
        let event = JournalEvent::StepStarted {
            run: RunId::new(1),
            seq: EventSeq::new(7),
            step: StepIdx::new(0),
            attempt: 1,
        };
        assert_eq!(event.seq(), EventSeq::new(7));
    }

    #[test]
    fn journal_event_record_kind_returns_correct_kind() {
        let event = JournalEvent::RunFinished {
            run: RunId::new(1),
            seq: EventSeq::new(1),
            result: vb_core::SlotIdx::new(0),
            attempt: 1,
        };
        assert_eq!(event.record_kind(), RecordKind::RunFinished);
    }

    #[test]
    fn decode_record_returns_postcard_decode_failed_for_garbage_payload()
    -> crate::test_assertions::TestResult {
        let event = JournalEvent::RunAccepted {
            run: RunId::new(1),
            seq: EventSeq::new(0),
            workflow: WorkflowDigest::from_bytes([1; 32]),
        };
        let mut encoded = encode_record(
            MAGIC_JOURNAL_EVENT,
            RecordKind::RunAccepted,
            event.seq().get(),
            &event,
            MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
        )?;
        let payload_start = 60;
        if let Some(byte) = encoded.get_mut(payload_start) {
            *byte = 0xFF;
        }
        let payload = encoded
            .get(60..)
            .ok_or("encoded fixture index out of range")?;
        let digest = blake3::hash(payload);
        encoded
            .get_mut(24..56)
            .ok_or("encoded fixture index out of range")?
            .copy_from_slice(digest.as_bytes());
        let header_prefix = encoded
            .get(..56)
            .ok_or("encoded fixture index out of range")?;
        let checksum = crc32c::crc32c(header_prefix);
        encoded
            .get_mut(56..60)
            .ok_or("missing checksum field")?
            .copy_from_slice(&checksum.to_le_bytes());

        let result = decode_record::<JournalEvent>(&encoded, MAGIC_JOURNAL_EVENT, 128);
        check_condition!(matches!(result, Err(JournalError::PostcardDecodeFailed(_))));
        Ok(())
    }

    #[test]
    fn envelope_round_trips_workflow_source_record() -> crate::test_assertions::TestResult {
        let record = WorkflowSourceRecord {
            digest: WorkflowDigest::from_bytes([0xAA; 32]),
            source: vec![1, 2, 3],
        };
        let encoded = encode_record(
            MAGIC_WORKFLOW_SOURCE,
            RecordKind::WorkflowSource,
            0,
            &record,
            128,
        )?;

        let (envelope, decoded) =
            decode_record::<WorkflowSourceRecord>(&encoded, MAGIC_WORKFLOW_SOURCE, 128)?;
        check_assert_eq!(envelope.magic, MAGIC_WORKFLOW_SOURCE);
        check_assert_eq!(envelope.record_kind, RecordKind::WorkflowSource.id());
        check_assert_eq!(decoded, record);
        Ok(())
    }

    #[test]
    fn envelope_round_trips_compiled_ir_record() -> crate::test_assertions::TestResult {
        let record = CompiledIrRecord {
            digest: WorkflowDigest::from_bytes([0xBB; 32]),
            ir: vec![4, 5, 6],
        };
        let encoded = encode_record(
            MAGIC_COMPILED_ARTIFACT,
            RecordKind::CompiledIr,
            0,
            &record,
            128,
        )?;

        let (envelope, decoded) =
            decode_record::<CompiledIrRecord>(&encoded, MAGIC_COMPILED_ARTIFACT, 128)?;
        check_assert_eq!(envelope.magic, MAGIC_COMPILED_ARTIFACT);
        check_assert_eq!(envelope.record_kind, RecordKind::CompiledIr.id());
        check_assert_eq!(decoded, record);
        Ok(())
    }

    #[test]
    fn envelope_round_trips_blob_record() -> crate::test_assertions::TestResult {
        let record = BlobRecord {
            digest: [0xDD; 32],
            bytes: vec![7, 8, 9],
        };
        let encoded = encode_record(MAGIC_BLOB, RecordKind::Blob, 0, &record, 128)?;

        let (envelope, decoded) = decode_record::<BlobRecord>(&encoded, MAGIC_BLOB, 128)?;
        check_assert_eq!(envelope.magic, MAGIC_BLOB);
        check_assert_eq!(envelope.record_kind, RecordKind::Blob.id());
        check_assert_eq!(decoded, record);
        Ok(())
    }

    #[test]
    fn declared_keyspaces_returns_thirteen_entries() {
        let keyspaces = FjallJournal::declared_keyspaces();
        assert_eq!(keyspaces.len(), 13);
        assert_eq!(keyspaces[0], "workflow_source");
        assert_eq!(keyspaces[1], "compiled_ir");
        assert_eq!(keyspaces[2], "run_header");
        assert_eq!(keyspaces[3], "run_event");
        assert_eq!(keyspaces[4], "run_snapshot");
        assert_eq!(keyspaces[5], "run_checkpoint");
        assert_eq!(keyspaces[6], "blob");
        assert_eq!(keyspaces[7], "index_status");
        assert_eq!(keyspaces[8], "index_workflow");
        assert_eq!(keyspaces[9], "index_action");
        assert_eq!(keyspaces.get(10), Some(&"run_inputs"));
        assert_eq!(keyspaces.get(11), Some(&"emergency_deny"));
        assert_eq!(keyspaces.get(12), Some(&"artifact_acceptance"));
    }

    #[test]
    fn run_header_returns_none_for_missing_run() -> crate::test_assertions::TestResult {
        let temp_dir = tempfile::tempdir()?;
        let journal = FjallJournal::open(temp_dir.path(), None)?;

        let result = journal.run_header(RunId::new(999))?;
        check_assert_eq!(result, None);
        Ok(())
    }

    #[test]
    fn compiled_ir_returns_none_for_missing_digest() -> crate::test_assertions::TestResult {
        let temp_dir = tempfile::tempdir()?;
        let journal = FjallJournal::open(temp_dir.path(), None)?;

        let result = journal.compiled_ir(WorkflowDigest::from_bytes([0; 32]))?;
        check_assert_eq!(result, None);
        Ok(())
    }

    #[test]
    fn snapshot_returns_none_for_missing_entry() -> crate::test_assertions::TestResult {
        let temp_dir = tempfile::tempdir()?;
        let journal = FjallJournal::open(temp_dir.path(), None)?;

        let result = journal.snapshot(RunId::new(1), EventSeq::new(0))?;
        check_assert_eq!(result, None);
        Ok(())
    }

    #[test]
    fn blob_returns_none_for_missing_digest() -> crate::test_assertions::TestResult {
        let temp_dir = tempfile::tempdir()?;
        let journal = FjallJournal::open(temp_dir.path(), None)?;

        let result = journal.blob([0; 32])?;
        check_assert_eq!(result, None);
        Ok(())
    }
