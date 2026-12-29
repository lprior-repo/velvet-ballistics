    #[test]
    fn journal_key_is_fixed_width() -> crate::test_assertions::TestResult {
        let key = journal_key(RunId::new(1), EventSeq::new(2));

        let key = key?;
        check_assert_eq!(key.len(), 17);
        Ok(())
    }

    #[test]
    fn run_event_key_uses_required_prefix_and_big_endian_layout()
    -> crate::test_assertions::TestResult {
        let key = run_event_key(RunId::new(0x0102_0304_0506_0708), EventSeq::new(9));

        let key = key?;
        let expected: [u8; 17] = [
            0x11, 0x01, 0x02, 0x03, 0x04, 0x05, 0x06, 0x07, 0x08, 0x00, 0x00, 0x00, 0x00, 0x00,
            0x00, 0x00, 0x09,
        ];
        check_assert_eq!(key.as_slice(), expected.as_slice());
        Ok(())
    }

    #[test]
    fn key_encoders_use_required_lengths() -> crate::test_assertions::TestResult {
        let digest = [7_u8; 32];

        let ws = workflow_source_key(digest)?;
        check_assert_eq!(ws.len(), 33);

        let ci = compiled_ir_key(digest)?;
        check_assert_eq!(ci.len(), 33);

        let rh = run_header_key(RunId::new(1))?;
        check_assert_eq!(rh.len(), 9);

        let rs = run_snapshot_key(RunId::new(1), EventSeq::new(2))?;
        check_assert_eq!(rs.len(), 17);

        let bl = blob_key(digest)?;
        check_assert_eq!(bl.len(), 33);

        let is = index_status_key(IndexStatusState::Other(3), 4, RunId::new(5))?;
        check_assert_eq!(is.len(), 18);

        let iw = index_workflow_key(WorkflowId::new(6), RunId::new(7))?;
        check_assert_eq!(iw.len(), 13);

        let ia = index_action_key(ActionId::new(8), RunId::new(9), StepIdx::new(10))?;
        check_assert_eq!(ia.len(), 13);
        Ok(())
    }

    #[test]
    fn encode_key_dispatches_to_existing_key_encoders() -> crate::test_assertions::TestResult {
        let digest = [9_u8; 32];

        let run_event = encode_key(StorageKey::RunEvent {
            run: RunId::new(0x0102_0304_0506_0708),
            seq: EventSeq::new(9),
        })?;
        let expected_run_event =
            run_event_key(RunId::new(0x0102_0304_0506_0708), EventSeq::new(9))?.to_vec();
        check_assert_eq!(run_event, expected_run_event);

        let blob = encode_key(StorageKey::Blob { digest })?;
        let expected_blob = blob_key(digest)?.to_vec();
        check_assert_eq!(blob, expected_blob);
        Ok(())
    }

    #[test]
    fn record_header_wrappers_encode_decode_and_verify_digest() -> crate::test_assertions::TestResult
    {
        let payload = b"compact payload";

        let header = encode_record_header(
            MAGIC_JOURNAL_EVENT,
            RecordKind::RunAccepted,
            7,
            payload,
            128,
        )?;
        check_assert_eq!(header.len(), RECORD_HEADER_BYTES);

        let decoded = decode_record_header(&header, MAGIC_JOURNAL_EVENT, 128)?;
        check_assert_eq!(decoded.magic, MAGIC_JOURNAL_EVENT);
        check_assert_eq!(decoded.record_kind, RecordKind::RunAccepted.id());
        check_assert_eq!(decoded.header_len, RECORD_HEADER_LEN);
        check_assert_eq!(decoded.payload_len, 15);
        check_assert_eq!(decoded.sequence, 7);
        verify_digest_match(payload, decoded.payload_digest)?;
        Ok(())
    }

    #[test]
    fn verify_digest_match_rejects_mismatched_payload() {
        let digest = *blake3::hash(b"original").as_bytes();

        let result = verify_digest_match(b"changed", digest);

        assert!(matches!(result, Err(JournalError::PayloadDigestMismatch)));
    }

    #[test]
    fn free_put_wrappers_delegate_to_journal_methods() -> crate::test_assertions::TestResult {
        let temp = tempfile::tempdir()?;
        let journal = open_store(temp.path())?;
        let source_bytes = vec![b'a'];
        let workflow_digest = WorkflowDigest::from_bytes(blake3::hash(&source_bytes).into());
        let blob_bytes = vec![b'b'];
        let blob_digest: [u8; DIGEST_BYTES] = blake3::hash(&blob_bytes).into();

        let source = WorkflowSourceRecord {
            digest: workflow_digest,
            source: source_bytes,
        };
        put_workflow_source(&journal, &source)?;
        let stored_source = journal.workflow_source(workflow_digest)?;
        check_assert_eq!(stored_source, Some(source));

        let compiled = compiled_ir_record(vec![b'i']);
        let compiled_digest = compiled.digest;
        put_compiled_ir(&journal, &compiled)?;
        let stored_compiled = journal.compiled_ir(compiled_digest)?;
        check_assert_eq!(stored_compiled, Some(compiled));

        let header = RunHeaderRecord {
            run: RunId::new(11),
            workflow_id: WorkflowId::new(12),
            compiled_digest,
            status: 1,
            accepted_at_ms: 13,
        };
        put_run_header(&journal, &header)?;
        let stored_header = journal.run_header(RunId::new(11))?;
        check_assert_eq!(stored_header, Some(header));

        let blob = BlobRecord {
            digest: blob_digest,
            bytes: blob_bytes,
        };
        put_blob(&journal, &blob)?;
        let stored_blob = read_blob(&journal, blob_digest)?;
        check_assert_eq!(stored_blob, Some(blob));
        Ok(())
    }

    #[test]
    fn envelope_round_trips_and_reports_metadata() -> crate::test_assertions::TestResult {
        let event = JournalEvent::RunFinished {
            run: RunId::new(99),
            seq: EventSeq::new(12),
            result: vb_core::SlotIdx::new(1),
            attempt: 1,
        };

        let encoded = encode_record(
            MAGIC_JOURNAL_EVENT,
            RecordKind::RunFinished,
            event.seq().get(),
            &event,
            128,
        );
        let encoded = encoded?;
        check_condition!(encoded.len() > 60, "encoded record must exceed header size");

        let (envelope, decoded_event) =
            decode_record::<JournalEvent>(&encoded, MAGIC_JOURNAL_EVENT, 128)?;
        check_assert_eq!(envelope.magic, MAGIC_JOURNAL_EVENT);
        check_assert_eq!(envelope.record_kind, RecordKind::RunFinished.id());
        check_assert_eq!(envelope.sequence, 12);
        check_assert_eq!(decoded_event, event);
        Ok(())
    }

    #[test]
    fn decode_rejects_corrupt_header_checksum() -> Result<(), String> {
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
        );
        let Ok(mut encoded) = encoded else {
            return Err("the test could not be set up".to_owned());
        };
        if let Some(byte) = encoded.get_mut(56) {
            *byte ^= 1;
        }

        let decoded = decode_record::<JournalEvent>(&encoded, MAGIC_JOURNAL_EVENT, 128);

        check_condition!(matches!(decoded, Err(JournalError::HeaderChecksumMismatch)));
        Ok(())
    }

    #[test]
    fn decode_rejects_corrupt_payload_digest() -> Result<(), String> {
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
        );
        let Ok(mut encoded) = encoded else {
            return Err("the test could not be set up".to_owned());
        };
        if let Some(byte) = encoded.get_mut(60) {
            *byte ^= 1;
        }

        let decoded = decode_record::<JournalEvent>(&encoded, MAGIC_JOURNAL_EVENT, 128);

        check_condition!(matches!(decoded, Err(JournalError::PayloadDigestMismatch)));
        Ok(())
    }

    #[test]
    fn decode_rejects_payload_before_allocation() -> Result<(), String> {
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
        );
        let Ok(encoded) = encoded else {
            return Err("the test could not be set up".to_owned());
        };

        let decoded = decode_record::<JournalEvent>(&encoded, MAGIC_JOURNAL_EVENT, 1);

        check_condition!(matches!(decoded, Err(JournalError::PayloadTooLarge { .. })));
        Ok(())
    }

    #[test]
    fn decode_rejects_bad_magic_and_unknown_kind() -> Result<(), String> {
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
            MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
        );
        let Ok(mut bad_magic) = encoded else {
            return Err("the test could not be set up".to_owned());
        };
        if let Some(byte) = bad_magic.get_mut(0) {
            *byte ^= 1;
        }

        let decoded = decode_record::<JournalEvent>(
            &bad_magic,
            MAGIC_JOURNAL_EVENT,
            MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
        );
        check_condition!(matches!(decoded, Err(JournalError::BadMagic { .. })));

        let encoded = encode_record(
            MAGIC_JOURNAL_EVENT,
            RecordKind::RunAccepted,
            event.seq().get(),
            &event,
            MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
        );
        let Ok(mut unknown_kind) = encoded else {
            return Err("the test could not be set up".to_owned());
        };
        if let Some(byte) = unknown_kind.get_mut(6) {
            *byte = 200;
        }
        if let Some(byte) = unknown_kind.get_mut(56) {
            *byte ^= 1;
        }

        let decoded = decode_record::<JournalEvent>(
            &unknown_kind,
            MAGIC_JOURNAL_EVENT,
            MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
        );
        check_condition!(matches!(
            decoded,
            Err(JournalError::UnknownRecordKind { .. })
        ));
        Ok(())
    }

    #[test]
    fn append_strict_batch_writes_all_events_with_single_fsync()
    -> crate::test_assertions::TestResult {
        let temp_dir = tempfile::tempdir()?;
        let journal = FjallJournal::open(temp_dir.path(), None)?;

        let run = RunId::new(61);
        let events = vec![
            JournalEvent::RunAccepted {
                run,
                seq: EventSeq::new(0),
                workflow: WorkflowDigest::from_bytes([1; 32]),
            },
            JournalEvent::StepStarted {
                run,
                seq: EventSeq::new(1),
                step: StepIdx::new(0),
                attempt: 1,
            },
            JournalEvent::RunFinished {
                run,
                seq: EventSeq::new(2),
                result: vb_core::SlotIdx::new(0),
                attempt: 1,
            },
        ];

        let result = journal.append_strict_batch(&events);
        result?;

        let replayed = journal.events_for_run(run)?;
        check_assert_eq!(replayed.len(), 3);
        check_assert_eq!(replayed, events);
        Ok(())
    }

    #[test]
    fn append_strict_batch_rejects_duplicate_within_batch() -> crate::test_assertions::TestResult {
        let temp_dir = tempfile::tempdir()?;
        let journal = FjallJournal::open(temp_dir.path(), None)?;

        let run = RunId::new(62);
        let event = JournalEvent::RunAccepted {
            run,
            seq: EventSeq::new(0),
            workflow: WorkflowDigest::from_bytes([1; 32]),
        };
        let events = vec![event.clone(), event.clone()];

        let result = journal.append_strict_batch(&events);
        check_condition!(
            matches!(result, Err(JournalError::DuplicateStagedKey { .. })),
            "expected DuplicateStagedKey for in-batch duplicate, got {:?}",
            result
        );
        Ok(())
    }

    #[test]
    fn batch_builder_collects_events() -> crate::test_assertions::TestResult {
        let mut builder = BatchBuilder::new();
        check_condition!(builder.is_empty());
        check_assert_eq!(builder.len(), 0);

        let run = RunId::new(63);
        builder.push(JournalEvent::RunAccepted {
            run,
            seq: EventSeq::new(0),
            workflow: WorkflowDigest::from_bytes([1; 32]),
        })?;
        check_assert_eq!(builder.len(), 1);
        check_condition!(!builder.is_empty());

        builder.push(JournalEvent::RunFinished {
            run,
            seq: EventSeq::new(1),
            result: vb_core::SlotIdx::new(0),
            attempt: 1,
        })?;
        check_assert_eq!(builder.len(), 2);
        check_assert_eq!(builder.as_slice().len(), 2);
        Ok(())
    }

    #[test]
    fn batch_builder_round_trips_via_append_strict_batch() -> crate::test_assertions::TestResult {
        let temp_dir = tempfile::tempdir()?;
        let journal = FjallJournal::open(temp_dir.path(), None)?;

        let run = RunId::new(64);
        let mut builder = BatchBuilder::new();
        builder.push(JournalEvent::RunAccepted {
            run,
            seq: EventSeq::new(0),
            workflow: WorkflowDigest::from_bytes([2; 32]),
        })?;
        builder.push(JournalEvent::StepStarted {
            run,
            seq: EventSeq::new(1),
            step: StepIdx::new(0),
            attempt: 1,
        })?;

        journal.append_strict_batch(builder.as_slice())?;
        let events = journal.events_for_run(run)?;
        check_assert_eq!(events.len(), 2);
        Ok(())
    }

    #[test]
    fn flush_profile_batches_strict_events_into_single_fsync() -> crate::test_assertions::TestResult
    {
        let temp_dir = tempfile::tempdir()?;
        let journal = open_store(temp_dir.path())?;
        let queue = JournalWriterQueue::new(4, 4, StorageLimits::DEFAULT)?;
        let run = RunId::new(58);
        let strict1 = JournalEvent::RunAccepted {
            run,
            seq: EventSeq::new(0),
            workflow: WorkflowDigest::from_bytes([6; 32]),
        };
        let strict2 = JournalEvent::RunFinished {
            run,
            seq: EventSeq::new(1),
            result: vb_core::SlotIdx::new(0),
            attempt: 1,
        };

        queue.enqueue_strict(strict1.clone())?;
        queue.enqueue_strict(strict2.clone())?;
        let report = flush_profile(&queue, &journal);

        let report = report?;
        check_assert_eq!(report.drained, 2);
        check_assert_eq!(report.written, 2);
        let events = read_run_events(&journal, run);
        let events = events?;
        check_assert_eq!(events, vec![strict1, strict2]);
        Ok(())
    }

    #[test]
    fn write_batch_commits_cross_keyspace_atomically() -> crate::test_assertions::TestResult {
        let temp_dir = tempfile::tempdir()?;
        let journal = FjallJournal::open(temp_dir.path(), None)?;

        let source_bytes = b"test workflow".to_vec();
        let digest = WorkflowDigest::from_bytes(blake3::hash(&source_bytes).into());
        let run = RunId::new(42);

        let mut batch = journal.batch();
        batch.put_workflow_source(&WorkflowSourceRecord {
            digest,
            source: source_bytes,
        })?;
        batch.put_run_header(&RunHeaderRecord {
            run,
            workflow_id: WorkflowId::new(7),
            compiled_digest: digest,
            status: 1,
            accepted_at_ms: 1234,
        })?;
        batch.commit()?;

        let source = journal.workflow_source(digest)?;
        check_condition!(source.is_some());
        check_assert_eq!(
            source.ok_or("missing value")?.source,
            b"test workflow".to_vec()
        );

        let header = journal.run_header(run)?;
        check_condition!(header.is_some());
        check_assert_eq!(header.ok_or("missing value")?.run, run);
        Ok(())
    }

    #[test]
    fn write_batch_strict_commits_with_durability() -> crate::test_assertions::TestResult {
        let temp_dir = tempfile::tempdir()?;
        let journal = FjallJournal::open(temp_dir.path(), None)?;

        let blob_bytes = b"blob data".to_vec();
        let digest: [u8; DIGEST_BYTES] = blake3::hash(&blob_bytes).into();
        let mut batch = journal.batch().strict();
        batch.put_blob(&BlobRecord {
            digest,
            bytes: blob_bytes,
        })?;
        batch.commit()?;

        let blob = journal.blob(digest)?;
        check_condition!(blob.is_some());
        check_assert_eq!(blob.ok_or("missing value")?.bytes, b"blob data".to_vec());
        Ok(())
    }

    #[test]
    fn write_batch_appends_events_and_indexes() -> crate::test_assertions::TestResult {
        let temp_dir = tempfile::tempdir()?;
        let journal = FjallJournal::open(temp_dir.path(), None)?;

        let run = RunId::new(99);
        let workflow = WorkflowId::new(5);
        let action = ActionId::new(3);
        let step = StepIdx::new(2);

        let mut batch = journal.batch();
        batch.append_event(&JournalEvent::RunAccepted {
            run,
            seq: EventSeq::new(0),
            workflow: WorkflowDigest::from_bytes([3; 32]),
        })?;
        batch.put_workflow_index(workflow, run)?;
        batch.put_action_index(action, run, step)?;
        batch.put_status_index(IndexStatusState::Submitted, 5678, run)?;
        batch.commit()?;

        let events = journal.events_for_run(run);
        let events = events?;
        check_assert_eq!(events.len(), 1);
        Ok(())
    }

    #[test]
    fn write_batch_empty_commit_succeeds() -> crate::test_assertions::TestResult {
        let temp_dir = tempfile::tempdir()?;
        let journal = FjallJournal::open(temp_dir.path(), None)?;

        let batch = journal.batch();
        check_condition!(batch.is_empty());
        check_assert_eq!(batch.len(), 0);
        batch.commit()?;
        Ok(())
    }

    #[test]
    fn write_batch_is_empty_after_construction() -> crate::test_assertions::TestResult {
        let temp_dir = tempfile::tempdir()?;
        let journal = FjallJournal::open(temp_dir.path(), None)?;

        let batch = journal.batch();
        check_condition!(batch.is_empty());
        check_assert_eq!(batch.len(), 0);
        Ok(())
    }

    #[test]
    fn write_batch_len_tracks_operations() -> crate::test_assertions::TestResult {
        let temp_dir = tempfile::tempdir()?;
        let journal = FjallJournal::open(temp_dir.path(), None)?;

        let source = b"a".to_vec();
        let digest = WorkflowDigest::from_bytes(blake3::hash(&source).into());
        let ir_record = compiled_ir_record(b"ir".to_vec());
        let mut batch = journal.batch();
        batch.put_workflow_source(&WorkflowSourceRecord { digest, source })?;
        check_assert_eq!(batch.len(), 1);
        check_condition!(!batch.is_empty());

        batch.put_compiled_ir(&ir_record)?;
        check_assert_eq!(batch.len(), 2);
        Ok(())
    }

    #[test]
    fn write_batch_snapshot_round_trips() -> crate::test_assertions::TestResult {
        let temp_dir = tempfile::tempdir()?;
        let journal = FjallJournal::open(temp_dir.path(), None)?;

        let run = RunId::new(77);
        let seq = EventSeq::new(5);
        let snapshot = RunSnapshot {
            run,
            seq,
            workflow: WorkflowDigest::from_bytes([5; 32]),
            slots: b"slot_data".to_vec(),
            taint: Vec::new(),
        };

        let mut batch = journal.batch();
        batch.put_snapshot(&snapshot)?;
        batch.commit()?;

        let loaded = journal.snapshot(run, seq)?;
        check_condition!(loaded.is_some());
        check_assert_eq!(loaded.ok_or("missing value")?.run, run);
        Ok(())
    }

    #[test]
    fn keyspace_profiles_match_effective_fjall_options() {
        use fjall::config::{BloomConstructionPolicy, FilterPolicyEntry};

        let hot = keyspace_options_for(KeyspaceProfile::Hot);
        assert!(!hot.expect_point_read_hits);
        assert_eq!(
            hot.filter_policy.iter().copied().collect::<Vec<_>>(),
            vec![FilterPolicyEntry::Bloom(
                BloomConstructionPolicy::BitsPerKey(10.0)
            )]
        );
        assert!(hot.kv_separation_opts.is_none());

        let cold = keyspace_options_for(KeyspaceProfile::Cold);
        assert_eq!(
            cold.kv_separation_opts
                .map(|options| options.separation_threshold),
            Some(4096)
        );

        let blob = keyspace_options_for(KeyspaceProfile::Blob);
        assert_eq!(
            blob.kv_separation_opts
                .map(|options| options.separation_threshold),
            Some(1024)
        );
    }

    fn check_open_keyspaces(journal: &FjallJournal) -> crate::test_assertions::TestResult {
        let mut expected = [
            "workflow_source",
            "compiled_ir",
            "run_header",
            "run_event",
            "run_snapshot",
            "run_checkpoint",
            "blob",
            "index_status",
            "index_workflow",
            "index_action",
            "run_inputs",
            "emergency_deny",
            "artifact_acceptance",
        ];
        check_assert_eq!(FjallJournal::declared_keyspaces(), expected);
        // Fjall lists the physical names in unspecified order.
        let mut opened: Vec<_> = journal.database.list_keyspace_names().iter()
            .map(ToString::to_string).collect();
        opened.sort_unstable();
        expected.sort_unstable();
        check_assert_eq!(opened, expected);
        Ok(())
    }

    #[test]
    fn journal_opens_declared_keyspaces_and_round_trips_typed_records()
    -> crate::test_assertions::TestResult {
        let temp_dir = tempfile::tempdir()?;
        let journal = FjallJournal::open(temp_dir.path(), None)?;
        check_open_keyspaces(&journal)?;

        let source_bytes = vec![b'n', b'a', b'm', b'e'];
        let workflow_digest = WorkflowDigest::from_bytes(blake3::hash(&source_bytes).into());
        let ir = compiled_ir_record(vec![1, 2, 3]);
        let compiled_digest = ir.digest;
        let source = WorkflowSourceRecord {
            digest: workflow_digest,
            source: source_bytes,
        };
        let header = RunHeaderRecord {
            run: RunId::new(3),
            workflow_id: WorkflowId::new(4),
            compiled_digest,
            status: 5,
            accepted_at_ms: 6,
        };
        let snapshot = RunSnapshot {
            run: RunId::new(3),
            seq: EventSeq::new(7),
            workflow: compiled_digest,
            slots: vec![8, 9],
            taint: Vec::new(),
        };
        let blob_bytes = vec![10, 11];
        let blob_digest: [u8; DIGEST_BYTES] = blake3::hash(&blob_bytes).into();
        let blob = BlobRecord {
            digest: blob_digest,
            bytes: blob_bytes,
        };

        journal.put_workflow_source(&source)?;
        journal.put_compiled_ir(&ir)?;
        journal.put_run_header(&header)?;
        journal.put_snapshot(&snapshot)?;
        journal.put_blob(&blob)?;
        journal.put_status_index(IndexStatusState::Submitted, 2, RunId::new(3))?;
        journal.put_workflow_index(WorkflowId::new(4), RunId::new(3))?;
        journal.put_action_index(ActionId::new(5), RunId::new(3), StepIdx::new(6))?;

        let found_source = journal.workflow_source(workflow_digest)?;
        check_assert_eq!(found_source, Some(source));

        let found_ir = journal.compiled_ir(compiled_digest)?;
        check_assert_eq!(found_ir, Some(ir));

        let found_header = journal.run_header(RunId::new(3))?;
        check_assert_eq!(found_header, Some(header));

        let found_snapshot = journal.snapshot(RunId::new(3), EventSeq::new(7))?;
        check_assert_eq!(found_snapshot, Some(snapshot));

        let found_blob = journal.blob(blob_digest)?;
        check_assert_eq!(found_blob, Some(blob));

        // Checkpoints and snapshots at the same run and sequence must coexist.
        let run = RunId::new(3);
        let seq = EventSeq::new(7);
        journal.put_checkpoint(run, seq, b"checkpoint")?;
        drop(journal);
        let reopened = FjallJournal::open(temp_dir.path(), None)?;
        check_open_keyspaces(&reopened)?;
        check_assert_eq!(reopened.snapshot(run, seq)?, found_snapshot);
        check_assert_eq!(reopened.checkpoints(run)?, vec![(seq, b"checkpoint".to_vec())]);
        Ok(())
    }

    #[test]
    fn non_journal_families_reject_wrong_record_kind() -> crate::test_assertions::TestResult {
        let source = WorkflowSourceRecord {
            digest: WorkflowDigest::from_bytes([1; 32]),
            source: vec![1],
        };

        let encoded = encode_record(
            MAGIC_WORKFLOW_SOURCE,
            RecordKind::WorkflowSource,
            0,
            &source,
            128,
        );
        check_condition!(encoded.is_ok(), "encoding must succeed for valid input");
        let encoded = encoded?;
        check_condition!(!encoded.is_empty(), "encoded bytes must be non-empty");
        let wrong_family = encode_record(
            MAGIC_COMPILED_ARTIFACT,
            RecordKind::WorkflowSource,
            0,
            &source,
            128,
        );

        check_condition!(matches!(
            wrong_family,
            Err(JournalError::RecordKindFamilyMismatch { .. })
        ));
        Ok(())
    }

    #[test]
    fn duplicate_event_append_is_rejected() -> crate::test_assertions::TestResult {
        let temp_dir = tempfile::tempdir()?;
        let journal = FjallJournal::open(temp_dir.path(), None)?;
        let event = JournalEvent::RunAccepted {
            run: RunId::new(9),
            seq: EventSeq::new(0),
            workflow: WorkflowDigest::from_bytes([3; 32]),
        };

        let first = journal.append_journaled(&event);
        let second = journal.append_journaled(&event);

        first?;
        check_condition!(matches!(second, Err(JournalError::DuplicateEvent { .. })));
        Ok(())
    }

    #[test]
    fn journal_writer_queue_counts_pending_durability_profiles()
    -> crate::test_assertions::TestResult {
        let queue = JournalWriterQueue::new(4, 4, StorageLimits::DEFAULT)?;
        let run = RunId::new(56);
        let journaled = JournalEvent::RunCancelled {
            run,
            seq: EventSeq::new(0),
            attempt: 1,
            reason: None,
        };
        let strict = JournalEvent::RunFailedEvent {
            run,
            seq: EventSeq::new(1),
            attempt: 1,
        };

        queue.enqueue_journaled(journaled)?;
        queue.enqueue_strict(strict)?;

        check_condition!(matches!(
            queue.pending_profile_counts(),
            Ok(counts) if counts.journaled == 1 && counts.strict == 1
        ));
        Ok(())
    }

    #[test]
    fn flush_profile_wrapper_flushes_queued_events() -> crate::test_assertions::TestResult {
        let temp_dir = tempfile::tempdir()?;
        let journal = open_store(temp_dir.path())?;
        let queue = JournalWriterQueue::new(4, 4, StorageLimits::DEFAULT)?;
        let run = RunId::new(57);
        let journaled = JournalEvent::RunAccepted {
            run,
            seq: EventSeq::new(0),
            workflow: WorkflowDigest::from_bytes([5; 32]),
        };
        let strict = JournalEvent::RunFinished {
            run,
            seq: EventSeq::new(1),
            result: vb_core::SlotIdx::new(0),
            attempt: 1,
        };

        queue.enqueue_journaled(journaled.clone())?;
        queue.enqueue_strict(strict.clone())?;
        let report = flush_profile(&queue, &journal);

        let report = report?;
        check_assert_eq!(report.drained, 2);
        check_assert_eq!(report.written, 2);
        let events = read_run_events(&journal, run);
        let events = events?;
        check_assert_eq!(events, vec![journaled, strict]);
        Ok(())
    }

    #[test]
    fn replay_returns_contiguous_events_for_run() -> crate::test_assertions::TestResult {
        let temp_dir = tempfile::tempdir()?;
        let journal = FjallJournal::open(temp_dir.path(), None)?;
        let run = RunId::new(11);
        let accepted = JournalEvent::RunAccepted {
            run,
            seq: EventSeq::new(0),
            workflow: WorkflowDigest::from_bytes([4; 32]),
        };
        let finished = JournalEvent::RunFinished {
            run,
            seq: EventSeq::new(1),
            result: vb_core::SlotIdx::new(0),
            attempt: 1,
        };

        journal.append_journaled(&accepted)?;
        journal.append_journaled(&finished)?;

        let replay = journal.events_for_run(run)?;
        check_assert_eq!(replay, vec![accepted, finished]);
        Ok(())
    }

    #[test]
    fn decode_rejects_truncated_header() {
        let truncated = [0u8; 30];

        let result = decode_record::<JournalEvent>(&truncated, MAGIC_JOURNAL_EVENT, 128);
        assert!(matches!(result, Err(JournalError::UnexpectedEof)));
    }

    #[test]
    fn decode_rejects_migration_required_schema() -> crate::test_assertions::TestResult {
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
        check_condition!(matches!(
            result,
            Err(JournalError::MigrationRequired { from: 0, to: 1 })
        ));
        Ok(())
    }

    #[test]
    fn decode_rejects_unsupported_future_schema() -> crate::test_assertions::TestResult {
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
        check_condition!(matches!(
            result,
            Err(JournalError::UnsupportedSchemaVersion { version: 99 })
        ));
        Ok(())
    }

    #[test]
    fn decode_rejects_record_kind_family_mismatch() -> crate::test_assertions::TestResult {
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
        let kind_bytes = 1u16.to_le_bytes();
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
        check_condition!(matches!(
            result,
            Err(JournalError::RecordKindFamilyMismatch {
                magic: MAGIC_JOURNAL_EVENT,
                kind: 1
            })
        ));
        Ok(())
    }

    #[test]
    fn decode_rejects_header_length_mismatch() -> crate::test_assertions::TestResult {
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
        check_condition!(matches!(
            result,
            Err(JournalError::HeaderLengthMismatch { found: 99 })
        ));
        Ok(())
    }

    #[test]
    fn decode_rejects_truncated_payload() -> crate::test_assertions::TestResult {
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
            MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
        )?;
        let truncated = encoded
            .get(..60)
            .ok_or("encoded fixture index out of range")?;

        let result = decode_record::<JournalEvent>(truncated, MAGIC_JOURNAL_EVENT, 128);
        check_condition!(matches!(result, Err(JournalError::UnexpectedEof)));
        Ok(())
    }
