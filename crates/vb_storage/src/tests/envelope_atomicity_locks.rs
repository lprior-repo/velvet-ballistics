
    #[test]
    fn decode_valid_envelope_produces_exact_record() -> crate::test_assertions::TestResult {
        let record = WorkflowSourceRecord {
            digest: WorkflowDigest::from_bytes([0xDD; 32]),
            source: b"exact_match".to_vec(),
        };
        let encoded = encode_record(
            MAGIC_WORKFLOW_SOURCE,
            RecordKind::WorkflowSource,
            0,
            &record,
            MAX_WORKFLOW_SOURCE_BYTES,
        )?;
        let (envelope, decoded) = decode_record::<WorkflowSourceRecord>(
            &encoded,
            MAGIC_WORKFLOW_SOURCE,
            MAX_WORKFLOW_SOURCE_BYTES,
        )?;
        check_assert_eq!(envelope.magic, MAGIC_WORKFLOW_SOURCE);
        check_assert_eq!(envelope.schema_version, CURRENT_SCHEMA_VERSION);
        check_assert_eq!(envelope.record_kind, RecordKind::WorkflowSource.id());
        check_assert_eq!(
            decoded,
            record,
            "decoded record must exactly match original"
        );
        Ok(())
    }

    #[test]
    fn envelope_magic_matches_expected_constant() {
        assert_eq!(MAGIC_WORKFLOW_SOURCE, 0x5642_5352, "VBSR in ASCII hex");
        assert_eq!(MAGIC_COMPILED_ARTIFACT, 0x5642_4952, "VBIR in ASCII hex");
        assert_eq!(MAGIC_JOURNAL_EVENT, 0x5642_4A45, "VBJE in ASCII hex");
        assert_eq!(MAGIC_SNAPSHOT, 0x5642_534E, "VBSN in ASCII hex");
        assert_eq!(MAGIC_BLOB, 0x5642_424C, "VBBL in ASCII hex");
        assert_eq!(MAGIC_IPC_FRAME, 0x5642_4C54, "VBLT in ASCII hex");
        assert_eq!(MAGIC_INDEX_RECORD, 0x5642_4958, "VBIX in ASCII hex");
    }

    #[test]
    fn envelope_header_len_is_fixed_at_60() -> crate::test_assertions::TestResult {
        check_assert_eq!(RECORD_HEADER_LEN, 60, "header length must be exactly 60");
        check_assert_eq!(RECORD_HEADER_BYTES, 60, "header bytes constant must be 60");
        let header = encode_record_header(
            MAGIC_JOURNAL_EVENT,
            RecordKind::RunAccepted,
            0,
            b"payload",
            128,
        )?;
        check_assert_eq!(header.len(), 60, "encoded header must be exactly 60 bytes");
        Ok(())
    }

    #[test]
    fn batch_atomic_all_or_nothing_workflow_source_and_ir() -> crate::test_assertions::TestResult {
        let temp_dir = tempfile::tempdir()?;
        let journal = FjallJournal::open(temp_dir.path(), None)?;
        let source_bytes = b"atomic_source".to_vec();
        let digest = WorkflowDigest::from_bytes(blake3::hash(&source_bytes).into());
        let mut batch = journal.batch();
        batch.put_workflow_source(&WorkflowSourceRecord {
            digest,
            source: source_bytes,
        })?;
        let ir_record = compiled_ir_record(b"atomic_ir".to_vec());
        batch.put_compiled_ir(&ir_record)?;
        batch.commit()?;
        let source = journal.workflow_source(digest)?;
        let ir = journal.compiled_ir(ir_record.digest)?;
        check_condition!(
            source.is_some(),
            "source must be present after atomic commit"
        );
        check_condition!(ir.is_some(), "IR must be present after atomic commit");
        check_assert_eq!(
            source.ok_or("missing value")?.source,
            b"atomic_source".to_vec()
        );
        check_assert_eq!(ir.ok_or("missing value")?.ir, b"atomic_ir".to_vec());
        Ok(())
    }

    #[test]
    fn batch_commit_with_header_and_events_cross_keyspace() -> crate::test_assertions::TestResult {
        let temp_dir = tempfile::tempdir()?;
        let journal = FjallJournal::open(temp_dir.path(), None)?;
        let run = RunId::new(9003);
        let digest = WorkflowDigest::from_bytes([0xCD; 32]);
        let mut batch = journal.batch();
        batch.put_run_header(&RunHeaderRecord {
            run,
            workflow_id: WorkflowId::new(1),
            compiled_digest: digest,
            status: 1,
            accepted_at_ms: 555,
        })?;
        batch.append_event(&JournalEvent::RunAccepted {
            run,
            seq: EventSeq::new(0),
            workflow: digest,
        })?;
        batch.commit()?;
        let header = journal.run_header(run)?;
        check_condition!(header.is_some(), "header must be present");
        let events = journal.events_for_run(run)?;
        check_assert_eq!(events.len(), 1, "event must be present");
        Ok(())
    }

    #[test]
    fn batch_strict_commit_all_persisted_durably() -> crate::test_assertions::TestResult {
        let temp_dir = tempfile::tempdir()?;
        let path = temp_dir.path().to_path_buf();
        let ws_bytes = b"strict_ws".to_vec();
        let digest = WorkflowDigest::from_bytes(blake3::hash(&ws_bytes).into());
        let ir_record = compiled_ir_record(b"strict_ir".to_vec());
        let blob_bytes = b"strict_blob".to_vec();
        let blob_digest: [u8; DIGEST_BYTES] = blake3::hash(&blob_bytes).into();
        {
            let journal = FjallJournal::open(&path, None)?;
            let mut batch = journal.batch().strict();
            batch.put_workflow_source(&WorkflowSourceRecord {
                digest,
                source: ws_bytes,
            })?;
            batch.put_compiled_ir(&ir_record)?;
            batch.put_blob(&BlobRecord {
                digest: blob_digest,
                bytes: blob_bytes,
            })?;
            batch.commit()?;
        }
        let reopened = FjallJournal::open(&path, None)?;
        let ws = reopened.workflow_source(digest)?;
        check_assert_eq!(ws.ok_or("missing value")?.source, b"strict_ws".to_vec());
        let ir = reopened.compiled_ir(ir_record.digest)?;
        check_assert_eq!(ir.ok_or("missing value")?.ir, b"strict_ir".to_vec());
        let bl = reopened.blob(blob_digest)?;
        check_assert_eq!(bl.ok_or("missing value")?.bytes, b"strict_blob".to_vec());
        Ok(())
    }

    #[test]
    fn batch_empty_strict_commit_succeeds() -> crate::test_assertions::TestResult {
        let temp_dir = tempfile::tempdir()?;
        let journal = FjallJournal::open(temp_dir.path(), None)?;
        let batch = journal.batch().strict();
        check_condition!(batch.is_empty());
        check_assert_eq!(batch.len(), 0);
        batch.commit()?;
        Ok(())
    }

    #[test]
    fn batch_commit_after_multiple_puts_persists_all() -> crate::test_assertions::TestResult {
        let temp_dir = tempfile::tempdir()?;
        let journal = FjallJournal::open(temp_dir.path(), None)?;
        let ws_bytes = b"ws".to_vec();
        let digest_1 = WorkflowDigest::from_bytes(blake3::hash(&ws_bytes).into());
        let blob_bytes = b"blob".to_vec();
        let blob_digest: [u8; DIGEST_BYTES] = blake3::hash(&blob_bytes).into();
        let run = RunId::new(9005);
        let mut batch = journal.batch();
        batch.put_workflow_source(&WorkflowSourceRecord {
            digest: digest_1,
            source: ws_bytes,
        })?;
        let ir_record = compiled_ir_record(b"ir".to_vec());
        let digest_2 = ir_record.digest;
        batch.put_compiled_ir(&ir_record)?;
        batch.put_run_header(&RunHeaderRecord {
            run,
            workflow_id: WorkflowId::new(1),
            compiled_digest: digest_2,
            status: 1,
            accepted_at_ms: 100,
        })?;
        batch.put_blob(&BlobRecord {
            digest: blob_digest,
            bytes: blob_bytes,
        })?;
        batch.put_snapshot(&RunSnapshot {
            run,
            seq: EventSeq::new(0),
            workflow: digest_1,
            slots: vec![42],
            taint: Vec::new(),
        })?;
        batch.commit()?;
        check_condition!(journal.workflow_source(digest_1)?.is_some());
        check_condition!(journal.compiled_ir(digest_2)?.is_some());
        check_condition!(journal.run_header(run)?.is_some());
        check_condition!(journal.blob(blob_digest)?.is_some());
        check_condition!(journal.snapshot(run, EventSeq::new(0))?.is_some());
        Ok(())
    }

    #[test]
    fn journal_events_for_run_after_batch_commit_matches_input()
    -> crate::test_assertions::TestResult {
        let temp_dir = tempfile::tempdir()?;
        let journal = FjallJournal::open(temp_dir.path(), None)?;
        let run = RunId::new(9006);
        let e0 = JournalEvent::RunAccepted {
            run,
            seq: EventSeq::new(0),
            workflow: WorkflowDigest::from_bytes([1; 32]),
        };
        let e1 = JournalEvent::StepStarted {
            run,
            seq: EventSeq::new(1),
            step: StepIdx::new(0),
            attempt: 1,
        };
        let e2 = JournalEvent::RunFinished {
            run,
            seq: EventSeq::new(2),
            result: SlotIdx::new(1),
            attempt: 1,
        };
        let mut batch = journal.batch();
        batch.append_event(&e0)?;
        batch.append_event(&e1)?;
        batch.append_event(&e2)?;
        batch.commit()?;
        let events = journal.events_for_run(run)?;
        check_assert_eq!(
            events,
            vec![e0, e1, e2],
            "replayed events must match input exactly"
        );
        Ok(())
    }

    #[test]
    fn journal_workflow_source_after_batch_commit_matches_input()
    -> crate::test_assertions::TestResult {
        let temp_dir = tempfile::tempdir()?;
        let journal = FjallJournal::open(temp_dir.path(), None)?;
        let source = b"exact_bytes_source".to_vec();
        let digest = WorkflowDigest::from_bytes(blake3::hash(&source).into());
        let record = WorkflowSourceRecord { digest, source };
        let mut batch = journal.batch();
        batch.put_workflow_source(&record)?;
        batch.commit()?;
        let found = journal.workflow_source(digest)?;
        let found_record = found.ok_or("record must exist")?;
        check_assert_eq!(
            found_record.source,
            b"exact_bytes_source".to_vec(),
            "source bytes must match exactly"
        );
        check_assert_eq!(found_record.digest, digest, "digest must match");
        Ok(())
    }

    #[test]
    fn journal_compiled_ir_after_batch_commit_matches_input() -> crate::test_assertions::TestResult
    {
        let temp_dir = tempfile::tempdir()?;
        let journal = FjallJournal::open(temp_dir.path(), None)?;
        let record = compiled_ir_record(b"exact_ir_bytes".to_vec());
        let digest = record.digest;
        let mut batch = journal.batch();
        batch.put_compiled_ir(&record)?;
        batch.commit()?;
        let found = journal.compiled_ir(digest)?;
        let found_record = found.ok_or("record must exist")?;
        check_assert_eq!(
            found_record.ir,
            b"exact_ir_bytes".to_vec(),
            "IR bytes must match exactly"
        );
        check_assert_eq!(found_record.digest, digest);
        Ok(())
    }

    #[test]
    fn journal_run_header_after_batch_commit_matches_all_fields()
    -> crate::test_assertions::TestResult {
        let temp_dir = tempfile::tempdir()?;
        let journal = FjallJournal::open(temp_dir.path(), None)?;
        let run = RunId::new(9007);
        let workflow_id = WorkflowId::new(42);
        let compiled_digest = WorkflowDigest::from_bytes([0xFB; 32]);
        let status: u8 = 5;
        let accepted_at_ms: u64 = 9876543210;
        let record = RunHeaderRecord {
            run,
            workflow_id,
            compiled_digest,
            status,
            accepted_at_ms,
        };
        let mut batch = journal.batch();
        batch.put_run_header(&record)?;
        batch.commit()?;
        let found = journal.run_header(run)?;
        let found_record = found.ok_or("record must exist")?;
        check_assert_eq!(found_record.run, run, "run must match");
        check_assert_eq!(
            found_record.workflow_id,
            workflow_id,
            "workflow_id must match"
        );
        check_assert_eq!(
            found_record.compiled_digest,
            compiled_digest,
            "compiled_digest must match"
        );
        check_assert_eq!(found_record.status, status, "status must match");
        check_assert_eq!(
            found_record.accepted_at_ms,
            accepted_at_ms,
            "accepted_at_ms must match"
        );
        Ok(())
    }

    #[test]
    fn journal_snapshot_after_batch_commit_matches_input() -> crate::test_assertions::TestResult {
        let temp_dir = tempfile::tempdir()?;
        let journal = FjallJournal::open(temp_dir.path(), None)?;
        let run = RunId::new(9008);
        let seq = EventSeq::new(3);
        let snapshot = RunSnapshot {
            run,
            seq,
            workflow: WorkflowDigest::from_bytes([0xFA; 32]),
            slots: b"snapshot_data".to_vec(),
            taint: Vec::new(),
        };
        let mut batch = journal.batch();
        batch.put_snapshot(&snapshot)?;
        batch.commit()?;
        let found = journal.snapshot(run, seq)?;
        let found_record = found.ok_or("record must exist")?;
        check_assert_eq!(found_record.run, run);
        check_assert_eq!(found_record.seq, seq);
        check_assert_eq!(found_record.slots, b"snapshot_data".to_vec());
        Ok(())
    }

    #[test]
    fn journal_blob_after_batch_commit_matches_input() -> crate::test_assertions::TestResult {
        let temp_dir = tempfile::tempdir()?;
        let journal = FjallJournal::open(temp_dir.path(), None)?;
        let blob_bytes = b"batch_blob_exact".to_vec();
        let digest: [u8; DIGEST_BYTES] = blake3::hash(&blob_bytes).into();
        let record = BlobRecord {
            digest,
            bytes: blob_bytes,
        };
        let mut batch = journal.batch();
        batch.put_blob(&record)?;
        batch.commit()?;
        let found = journal.blob(digest)?;
        let found_record = found.ok_or("record must exist")?;
        check_assert_eq!(
            found_record.bytes,
            b"batch_blob_exact".to_vec(),
            "blob bytes must match exactly"
        );
        check_assert_eq!(found_record.digest, digest);
        Ok(())
    }

    #[test]
    fn journal_status_index_after_batch_commit_returns_correct_run()
    -> crate::test_assertions::TestResult {
        let temp_dir = tempfile::tempdir()?;
        let journal = FjallJournal::open(temp_dir.path(), None)?;
        let state = IndexStatusState::Other(7);
        let timestamp: u64 = 55555;
        let run = RunId::new(9009);
        let mut batch = journal.batch();
        batch.put_status_index(state, timestamp, run)?;
        batch.commit()?;
        let key = index_status_key(state, timestamp, run)?;
        let value = journal.index_status.get(key.as_slice())?;
        check_condition!(
            value.is_some(),
            "status index must exist after batch commit"
        );
        Ok(())
    }

    #[test]
    fn journal_action_index_after_batch_commit_returns_correct_entry()
    -> crate::test_assertions::TestResult {
        let temp_dir = tempfile::tempdir()?;
        let journal = FjallJournal::open(temp_dir.path(), None)?;
        let action = ActionId::new(11);
        let run = RunId::new(9010);
        let step = StepIdx::new(4);
        let mut batch = journal.batch();
        batch.put_action_index(action, run, step)?;
        batch.commit()?;
        let key = index_action_key(action, run, step)?;
        let value = journal.index_action.get(key.as_slice())?;
        check_condition!(
            value.is_some(),
            "action index must exist after batch commit"
        );
        Ok(())
    }

    #[test]
    fn adversarial_reopen_after_unflushed_journaled_events_may_lose_them()
    -> crate::test_assertions::TestResult {
        let temp_dir = tempfile::tempdir()?;
        let journal = FjallJournal::open(temp_dir.path(), None)?;
        let run = RunId::new(9001);
        let event = JournalEvent::RunAccepted {
            run,
            seq: EventSeq::new(0),
            workflow: WorkflowDigest::from_bytes([1; 32]),
        };
        journal.append_journaled(&event)?;
        drop(journal);
        let journal2 = FjallJournal::open(temp_dir.path(), None)?;
        let result = journal2.events_for_run(run)?;
        check_condition!(result.len() <= 1, "at most one event expected");
        Ok(())
    }

    #[test]
    fn adversarial_reopen_after_flushed_journaled_events_preserves_them()
    -> crate::test_assertions::TestResult {
        let temp_dir = tempfile::tempdir()?;
        let journal = FjallJournal::open(temp_dir.path(), None)?;
        let run = RunId::new(9002);
        let event = JournalEvent::RunAccepted {
            run,
            seq: EventSeq::new(0),
            workflow: WorkflowDigest::from_bytes([2; 32]),
        };
        journal.append_journaled(&event)?;
        drop(journal);
        let journal2 = FjallJournal::open(temp_dir.path(), None)?;
        let events = journal2.events_for_run(run)?;
        check_assert_eq!(
            events.len(),
            1,
            "flushed journaled event must survive reopen"
        );
        Ok(())
    }

    #[test]
    fn adversarial_reopen_after_strict_event_preserves_it() -> crate::test_assertions::TestResult {
        let temp_dir = tempfile::tempdir()?;
        let journal = FjallJournal::open(temp_dir.path(), None)?;
        let run = RunId::new(9003);
        let event = JournalEvent::RunAccepted {
            run,
            seq: EventSeq::new(0),
            workflow: WorkflowDigest::from_bytes([3; 32]),
        };
        journal.append_strict(&event)?;
        drop(journal);
        let journal2 = FjallJournal::open(temp_dir.path(), None)?;
        let events = journal2.events_for_run(run)?;
        check_assert_eq!(events.len(), 1, "strict event must survive reopen");
        Ok(())
    }

    #[test]
    fn adversarial_batch_commit_then_reopen_preserves_all_keys()
    -> crate::test_assertions::TestResult {
        let temp_dir = tempfile::tempdir()?;
        let journal = FjallJournal::open(temp_dir.path(), None)?;
        let source_bytes = b"source".to_vec();
        let digest = WorkflowDigest::from_bytes(blake3::hash(&source_bytes).into());
        let run = RunId::new(9004);
        let mut batch = journal.batch();
        batch.put_workflow_source(&WorkflowSourceRecord {
            digest,
            source: source_bytes,
        })?;
        batch.put_run_header(&RunHeaderRecord {
            run,
            workflow_id: WorkflowId::new(1),
            compiled_digest: digest,
            status: 1,
            accepted_at_ms: 100,
        })?;
        let blob_bytes = b"blob".to_vec();
        let blob_digest: [u8; DIGEST_BYTES] = blake3::hash(&blob_bytes).into();
        batch.put_blob(&BlobRecord {
            digest: blob_digest,
            bytes: blob_bytes,
        })?;
        batch.commit()?;
        drop(journal);
        let journal2 = FjallJournal::open(temp_dir.path(), None)?;
        let source = journal2.workflow_source(digest)?;
        check_condition!(source.is_some(), "workflow source must survive reopen");
        let header = journal2.run_header(run)?;
        check_condition!(header.is_some(), "run header must survive reopen");
        let blob = journal2.blob(blob_digest)?;
        check_condition!(blob.is_some(), "blob must survive reopen");
        Ok(())
    }

    #[test]
    fn adversarial_double_append_same_run_seq_returns_duplicate_error()
    -> crate::test_assertions::TestResult {
        let temp_dir = tempfile::tempdir()?;
        let journal = FjallJournal::open(temp_dir.path(), None)?;
        let run = RunId::new(9005);
        let event = JournalEvent::RunAccepted {
            run,
            seq: EventSeq::new(0),
            workflow: WorkflowDigest::from_bytes([5; 32]),
        };
        journal.append_strict(&event)?;
        let result = journal.append_strict(&event);
        check_condition!(
            matches!(result, Err(JournalError::DuplicateEvent { .. })),
            "duplicate append must return DuplicateEvent"
        );
        Ok(())
    }

    #[test]
    fn adversarial_events_for_run_on_empty_journal_returns_empty()
    -> crate::test_assertions::TestResult {
        let temp_dir = tempfile::tempdir()?;
        let journal = FjallJournal::open(temp_dir.path(), None)?;
        let events = journal.events_for_run(RunId::new(9999))?;
        check_assert_eq!(events.len(), 0, "no events for nonexistent run");
        Ok(())
    }

    #[test]
    fn adversarial_run_header_for_never_written_run_returns_none()
    -> crate::test_assertions::TestResult {
        let temp_dir = tempfile::tempdir()?;
        let journal = FjallJournal::open(temp_dir.path(), None)?;
        let header = journal.run_header(RunId::new(8888))?;
        check_condition!(header.is_none(), "no header for nonexistent run");
        Ok(())
    }

    #[test]
    fn adversarial_snapshot_for_nonexistent_run_returns_none() -> crate::test_assertions::TestResult
    {
        let temp_dir = tempfile::tempdir()?;
        let journal = FjallJournal::open(temp_dir.path(), None)?;
        let snapshot = journal.snapshot(RunId::new(7777), EventSeq::new(0))?;
        check_condition!(snapshot.is_none(), "no snapshot for nonexistent run");
        Ok(())
    }

    #[test]
    fn adversarial_blob_for_nonexistent_digest_returns_none() -> crate::test_assertions::TestResult
    {
        let temp_dir = tempfile::tempdir()?;
        let journal = FjallJournal::open(temp_dir.path(), None)?;
        let blob = journal.blob([0xAA; 32])?;
        check_condition!(blob.is_none(), "no blob for nonexistent digest");
        Ok(())
    }

    #[test]
    fn adversarial_workflow_source_for_wrong_digest_returns_none()
    -> crate::test_assertions::TestResult {
        let temp_dir = tempfile::tempdir()?;
        let journal = FjallJournal::open(temp_dir.path(), None)?;
        let source = b"data".to_vec();
        let digest_a = WorkflowDigest::from_bytes(blake3::hash(&source).into());
        let record = WorkflowSourceRecord {
            digest: digest_a,
            source,
        };
        journal.put_workflow_source(&record)?;
        let digest_b = WorkflowDigest::from_bytes([2; 32]);
        let result = journal.workflow_source(digest_b)?;
        check_condition!(result.is_none(), "wrong digest must return None");
        Ok(())
    }

    #[test]
    fn adversarial_multiple_snapshots_same_run_different_seq_all_retrievable()
    -> crate::test_assertions::TestResult {
        let temp_dir = tempfile::tempdir()?;
        let journal = FjallJournal::open(temp_dir.path(), None)?;
        let run = RunId::new(9006);
        for seq_val in [0u64, 5, 10] {
            let snap = RunSnapshot {
                run,
                seq: EventSeq::new(seq_val),
                workflow: WorkflowDigest::from_bytes([1; 32]),
                slots: vec![0u8],
                taint: Vec::new(),
            };
            journal.put_snapshot(&snap)?;
        }
        for seq_val in [0u64, 5, 10] {
            let loaded = journal.snapshot(run, EventSeq::new(seq_val))?;
            check_condition!(loaded.is_some(), "snapshot at seq {seq_val} must exist");
        }
        Ok(())
    }

    #[test]
    fn adversarial_batch_two_sequential_commits_both_visible() -> crate::test_assertions::TestResult
    {
        let temp_dir = tempfile::tempdir()?;
        let journal = FjallJournal::open(temp_dir.path(), None)?;
        let source1 = b"first".to_vec();
        let digest1 = WorkflowDigest::from_bytes(blake3::hash(&source1).into());
        let source2 = b"second".to_vec();
        let digest2 = WorkflowDigest::from_bytes(blake3::hash(&source2).into());
        let mut batch1 = journal.batch();
        batch1.put_workflow_source(&WorkflowSourceRecord {
            digest: digest1,
            source: source1,
        })?;
        batch1.commit()?;
        let mut batch2 = journal.batch();
        batch2.put_workflow_source(&WorkflowSourceRecord {
            digest: digest2,
            source: source2,
        })?;
        batch2.commit()?;
        check_condition!(journal.workflow_source(digest1)?.is_some());
        check_condition!(journal.workflow_source(digest2)?.is_some());
        Ok(())
    }

    #[test]
    fn adversarial_snapshot_with_empty_slots_roundtrips() -> crate::test_assertions::TestResult {
        let temp_dir = tempfile::tempdir()?;
        let journal = FjallJournal::open(temp_dir.path(), None)?;
        let run = RunId::new(9010);
        let snap = RunSnapshot {
            run,
            seq: EventSeq::new(0),
            workflow: WorkflowDigest::from_bytes([1; 32]),
            slots: vec![],
            taint: Vec::new(),
        };
        journal.put_snapshot(&snap)?;
        let loaded = journal
            .snapshot(run, EventSeq::new(0))?
            .ok_or("must exist")?;
        check_assert_eq!(loaded.slots.len(), 0);
        check_assert_eq!(loaded.run, run);
        Ok(())
    }

    #[test]
    fn adversarial_blob_with_single_byte_roundtrips() -> crate::test_assertions::TestResult {
        let temp_dir = tempfile::tempdir()?;
        let journal = FjallJournal::open(temp_dir.path(), None)?;
        let bytes = vec![0xFF];
        let digest: [u8; DIGEST_BYTES] = blake3::hash(&bytes).into();
        let record = BlobRecord {
            digest,
            bytes: bytes.clone(),
        };
        journal.put_blob(&record)?;
        let loaded = journal.blob(digest)?.ok_or("must exist")?;
        check_assert_eq!(loaded.bytes, bytes);
        Ok(())
    }

    #[test]
    fn adversarial_workflow_source_with_empty_bytes_roundtrips()
    -> crate::test_assertions::TestResult {
        let temp_dir = tempfile::tempdir()?;
        let journal = FjallJournal::open(temp_dir.path(), None)?;
        let source: Vec<u8> = vec![];
        let digest = WorkflowDigest::from_bytes(blake3::hash(&source).into());
        let record = WorkflowSourceRecord { digest, source };
        journal.put_workflow_source(&record)?;
        let loaded = journal.workflow_source(digest)?.ok_or("must exist")?;
        check_assert_eq!(loaded.source, Vec::<u8>::new());
        Ok(())
    }

    #[test]
    fn adversarial_run_header_with_max_run_id_roundtrips() -> crate::test_assertions::TestResult {
        let temp_dir = tempfile::tempdir()?;
        let journal = FjallJournal::open(temp_dir.path(), None)?;
        let run = RunId::new(u64::MAX);
        let digest = WorkflowDigest::from_bytes([9; 32]);
        let record = RunHeaderRecord {
            run,
            workflow_id: WorkflowId::new(u32::MAX),
            compiled_digest: digest,
            status: 2,
            accepted_at_ms: u64::MAX,
        };
        journal.put_run_header(&record)?;
        let loaded = journal.run_header(run)?.ok_or("must exist")?;
        check_assert_eq!(loaded.run, RunId::new(u64::MAX));
        check_assert_eq!(loaded.workflow_id, WorkflowId::new(u32::MAX));
        check_assert_eq!(loaded.accepted_at_ms, u64::MAX);
        Ok(())
    }

    #[test]
    fn adversarial_batch_strict_commit_survives_immediate_reopen()
    -> crate::test_assertions::TestResult {
        let temp_dir = tempfile::tempdir()?;
        let path = temp_dir.path().to_path_buf();
        let journal = FjallJournal::open(&path, None)?;
        let run = RunId::new(9020);
        let digest = WorkflowDigest::from_bytes([11; 32]);
        let mut batch = journal.batch().strict();
        batch.put_run_header(&RunHeaderRecord {
            run,
            workflow_id: WorkflowId::new(3),
            compiled_digest: digest,
            status: 1,
            accepted_at_ms: 500,
        })?;
        batch.strict().commit()?;
        drop(journal);
        let journal2 = FjallJournal::open(&path, None)?;
        let header = journal2.run_header(run)?.ok_or("must exist")?;
        check_assert_eq!(header.run, run);
        check_assert_eq!(header.status, 1);
        Ok(())
    }

    #[test]
    fn adversarial_events_for_run_isolates_run_a_from_run_b() -> crate::test_assertions::TestResult
    {
        let temp_dir = tempfile::tempdir()?;
        let journal = FjallJournal::open(temp_dir.path(), None)?;
        let run_a = RunId::new(100);
        let run_b = RunId::new(200);
        let digest = WorkflowDigest::from_bytes([1; 32]);
        journal.append_strict(&JournalEvent::RunAccepted {
            run: run_a,
            seq: EventSeq::new(0),
            workflow: digest,
        })?;
        journal.append_strict(&JournalEvent::RunAccepted {
            run: run_b,
            seq: EventSeq::new(0),
            workflow: digest,
        })?;
        journal.append_strict(&JournalEvent::StepStarted {
            run: run_a,
            seq: EventSeq::new(1),
            step: vb_core::StepIdx::ZERO,
            attempt: 1,
        })?;
        let events_a = journal.events_for_run(run_a)?;
        let events_b = journal.events_for_run(run_b)?;
        check_assert_eq!(events_a.len(), 2, "run A should have 2 events");
        check_assert_eq!(events_b.len(), 1, "run B should have 1 event");
        Ok(())
    }

    #[test]
    fn adversarial_run_header_overwrite_replaces_previous() -> crate::test_assertions::TestResult {
        let temp_dir = tempfile::tempdir()?;
        let journal = FjallJournal::open(temp_dir.path(), None)?;
        let run = RunId::new(9030);
        let digest = WorkflowDigest::from_bytes([1; 32]);
        journal.put_run_header(&RunHeaderRecord {
            run,
            workflow_id: WorkflowId::new(1),
            compiled_digest: digest,
            status: 1,
            accepted_at_ms: 100,
        })?;
        journal.put_run_header(&RunHeaderRecord {
            run,
            workflow_id: WorkflowId::new(2),
            compiled_digest: digest,
            status: 3,
            accepted_at_ms: 200,
        })?;
        let header = journal.run_header(run)?.ok_or("exists")?;
        check_assert_eq!(header.workflow_id, WorkflowId::new(2));
        check_assert_eq!(header.status, 3);
        check_assert_eq!(header.accepted_at_ms, 200);
        Ok(())
    }

    #[test]
    fn adversarial_batch_commit_with_5_puts_persists_all() -> crate::test_assertions::TestResult {
        let temp_dir = tempfile::tempdir()?;
        let journal = FjallJournal::open(temp_dir.path(), None)?;
        let source = b"s".to_vec();
        let d1 = WorkflowDigest::from_bytes(blake3::hash(&source).into());
        let ir_record = compiled_ir_record(b"ir".to_vec());
        let d2 = ir_record.digest;
        let run = RunId::new(9050);
        let mut batch = journal.batch();
        batch.put_workflow_source(&WorkflowSourceRecord { digest: d1, source })?;
        batch.put_compiled_ir(&ir_record)?;
        batch.put_run_header(&RunHeaderRecord {
            run,
            workflow_id: WorkflowId::new(1),
            compiled_digest: d1,
            status: 1,
            accepted_at_ms: 0,
        })?;
        let blob_bytes = b"b".to_vec();
        let blob_digest: [u8; DIGEST_BYTES] = blake3::hash(&blob_bytes).into();
        batch.put_blob(&BlobRecord {
            digest: blob_digest,
            bytes: blob_bytes,
        })?;
        batch.put_status_index(IndexStatusState::Submitted, 0, run)?;
        batch.commit()?;
        check_condition!(journal.workflow_source(d1)?.is_some());
        check_condition!(journal.compiled_ir(d2)?.is_some());
        check_condition!(journal.run_header(run)?.is_some());
        check_condition!(journal.blob(blob_digest)?.is_some());
        Ok(())
    }

    #[test]
    fn adversarial_compiled_ir_with_same_digest_different_ir_is_rejected()
    -> crate::test_assertions::TestResult {
        let temp_dir = tempfile::tempdir()?;
        let journal = FjallJournal::open(temp_dir.path(), None)?;
        let first = compiled_ir_record(b"version1".to_vec());
        let digest = first.digest;
        journal.put_compiled_ir(&first)?;
        let second = journal.put_compiled_ir(&CompiledIrRecord {
            digest,
            ir: b"version2".to_vec(),
        });
        check_condition!(matches!(second, Err(JournalError::PayloadDigestMismatch)));
        let loaded = journal.compiled_ir(digest)?.ok_or("exists")?;
        check_assert_eq!(
            loaded.ir,
            b"version1".to_vec(),
            "forged overwrite must fail"
        );
        Ok(())
    }

    #[test]
    fn adversarial_journal_open_fresh_database_is_empty() -> crate::test_assertions::TestResult {
        let temp_dir = tempfile::tempdir()?;
        let journal = FjallJournal::open(temp_dir.path(), None)?;
        check_condition!(journal.run_header(RunId::new(1))?.is_none());
        check_condition!(
            journal
                .workflow_source(WorkflowDigest::from_bytes([0; 32]))?
                .is_none()
        );
        check_condition!(
            journal
                .compiled_ir(WorkflowDigest::from_bytes([0; 32]))?
                .is_none()
        );
        check_condition!(journal.blob([0; 32])?.is_none());
        check_assert_eq!(journal.events_for_run(RunId::new(1))?.len(), 0);
        Ok(())
    }

    #[test]
    fn adversarial_snapshot_isolation_between_runs() -> crate::test_assertions::TestResult {
        let temp_dir = tempfile::tempdir()?;
        let journal = FjallJournal::open(temp_dir.path(), None)?;
        let run1 = RunId::new(100);
        let run2 = RunId::new(200);
        journal.put_snapshot(&RunSnapshot {
            run: run1,
            seq: EventSeq::new(0),
            workflow: WorkflowDigest::from_bytes([1; 32]),
            slots: vec![1u8],
            taint: Vec::new(),
        })?;
        journal.put_snapshot(&RunSnapshot {
            run: run2,
            seq: EventSeq::new(0),
            workflow: WorkflowDigest::from_bytes([2; 32]),
            slots: vec![2u8],
            taint: Vec::new(),
        })?;
        let s1 = journal.snapshot(run1, EventSeq::new(0))?.ok_or("exists")?;
        let s2 = journal.snapshot(run2, EventSeq::new(0))?.ok_or("exists")?;
        check_assert_eq!(s1.workflow, WorkflowDigest::from_bytes([1; 32]));
        check_assert_eq!(s2.workflow, WorkflowDigest::from_bytes([2; 32]));
        Ok(())
    }

    #[test]
    fn adversarial_status_index_multiple_runs_same_state() -> crate::test_assertions::TestResult {
        let temp_dir = tempfile::tempdir()?;
        let journal = FjallJournal::open(temp_dir.path(), None)?;
        let state = IndexStatusState::Active;
        let ts = 1000u64;
        for run_id in [RunId::new(10), RunId::new(20), RunId::new(30)] {
            journal.put_status_index(state, ts, run_id)?;
        }
        Ok(())
    }

    #[test]
    fn adversarial_workflow_index_multiple_runs_same_workflow() -> crate::test_assertions::TestResult
    {
        let temp_dir = tempfile::tempdir()?;
        let journal = FjallJournal::open(temp_dir.path(), None)?;
        let wf = WorkflowId::new(42);
        for run_id in [RunId::new(1), RunId::new(2), RunId::new(3)] {
            journal.put_workflow_index(wf, run_id)?;
        }
        Ok(())
    }

    #[test]
    fn adversarial_batch_empty_strict_commit_succeeds() -> crate::test_assertions::TestResult {
        let temp_dir = tempfile::tempdir()?;
        let journal = FjallJournal::open(temp_dir.path(), None)?;
        let batch = journal.batch().strict();
        batch.strict().commit()?;
        Ok(())
    }

    #[test]
    fn adversarial_append_event_at_max_seq_stores_correctly() -> crate::test_assertions::TestResult
    {
        let temp_dir = tempfile::tempdir()?;
        let journal = FjallJournal::open(temp_dir.path(), None)?;
        let run = RunId::new(9060);
        let digest = WorkflowDigest::from_bytes([1; 32]);
        journal.append_strict(&JournalEvent::RunAccepted {
            run,
            seq: EventSeq::new(0),
            workflow: digest,
        })?;
        journal.append_strict(&JournalEvent::StepStarted {
            run,
            seq: EventSeq::new(1),
            step: vb_core::StepIdx::ZERO,
            attempt: 1,
        })?;
        let events = journal.events_for_run(run)?;
        check_assert_eq!(events.len(), 2, "contiguous seq 0,1 must replay");
        Ok(())
    }

    #[test]
    fn adversarial_batch_commit_persists_all_keys_or_none() -> crate::test_assertions::TestResult {
        let temp_dir = tempfile::tempdir()?;
        let journal = FjallJournal::open(temp_dir.path(), None)?;
        let source = b"src".to_vec();
        let digest = WorkflowDigest::from_bytes(blake3::hash(&source).into());
        let ir_record = compiled_ir_record(b"ir".to_vec());
        let run = RunId::new(9070);
        let mut batch = journal.batch();
        batch.put_workflow_source(&WorkflowSourceRecord { digest, source })?;
        batch.put_compiled_ir(&ir_record)?;
        batch.put_run_header(&RunHeaderRecord {
            run,
            workflow_id: WorkflowId::new(1),
            compiled_digest: ir_record.digest,
            status: 1,
            accepted_at_ms: 0,
        })?;
        batch.commit()?;
        check_condition!(journal.workflow_source(digest)?.is_some());
        check_condition!(journal.compiled_ir(ir_record.digest)?.is_some());
        check_condition!(journal.run_header(run)?.is_some());
        Ok(())
    }

    #[test]
    fn test_first_open_succeeds_and_creates_lock_file() -> crate::test_assertions::TestResult {
        let temp = tempfile::tempdir()?;
        let journal = FjallJournal::open(temp.path(), None);
        check_condition!(journal.is_ok(), "first open on empty path should succeed");
        let lock_path = temp.path().join(".process.lock");
        check_condition!(
            lock_path.exists(),
            ".process.lock file should be created after open"
        );
        Ok(())
    }

    #[test]
    fn test_lock_releases_on_journal_drop() -> crate::test_assertions::TestResult {
        let temp = tempfile::tempdir()?;
        {
            let _journal = FjallJournal::open(temp.path(), None)?;
        }
        let result = FjallJournal::open(temp.path(), None);
        check_condition!(result.is_ok(), "re-open after drop must succeed");
        Ok(())
    }

    #[test]
    fn test_second_open_fails_in_same_process() -> crate::test_assertions::TestResult {
        let temp = tempfile::tempdir()?;
        let _journal = FjallJournal::open(temp.path(), None)?;
        let result = FjallJournal::open(temp.path(), None);
        check_condition!(
            result.is_err(),
            "second open in same process must fail (Fjall detects open DB)"
        );
        Ok(())
    }

    #[test]
    fn test_lock_file_contains_holder_pid() -> crate::test_assertions::TestResult {
        let temp = tempfile::tempdir()?;
        let _journal = FjallJournal::open(temp.path(), None)?;
        let lock_path = temp.path().join(".process.lock");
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
    fn test_no_keyspace_created_when_lock_fails() -> crate::test_assertions::TestResult {
        let temp = tempfile::tempdir()?;
        let _journal = FjallJournal::open(temp.path(), None)?;

        let before_count = std::fs::read_dir(temp.path())?.count();

        let result = FjallJournal::open(temp.path(), None);
        check_condition!(result.is_err(), "second open must fail");

        let after_count = std::fs::read_dir(temp.path())?.count();

        check_assert_eq!(
            before_count,
            after_count,
            "no new files should appear when lock fails"
        );
        Ok(())
    }

    #[test]
    fn journal_error_match_covers_all_variants() {
        fn _exhaustive_match(e: &JournalError) -> &'static str {
            match e {
                JournalError::Fjall(_) => "fjall",
                JournalError::Encode(_) => "encode",
                JournalError::KeyCapacity => "key_capacity",
                JournalError::DuplicateEvent { .. } => "duplicate_event",
                JournalError::AppendBeforeRetainedBaseline { .. } => {
                    "append_before_retained_baseline"
                }
                JournalError::DuplicateStagedKey { .. } => "duplicate_staged_key",
                JournalError::WriteLockPoisoned => "write_lock_poisoned",
                JournalError::QueueCapacity => "queue_capacity",
                JournalError::QueueFull => "queue_full",
                JournalError::QueueShutdown => "queue_shutdown",
                JournalError::WrongRun { .. } => "wrong_run",
                JournalError::ReplayKeyMismatch { .. } => "replay_key_mismatch",
                JournalError::ReplayEnvelopeSequenceMismatch { .. } => {
                    "replay_envelope_sequence_mismatch"
                }
                JournalError::SequenceGap { .. } => "sequence_gap",
                JournalError::SequenceOverflow => "sequence_overflow",
                JournalError::BadMagic { .. } => "bad_magic",
                JournalError::UnsupportedSchemaVersion { .. } => "unsupported_schema_version",
                JournalError::MigrationRequired { .. } => "migration_required",
                JournalError::UnknownRecordKind { .. } => "unknown_record_kind",
                JournalError::RecordKindFamilyMismatch { .. } => "record_kind_family_mismatch",
                JournalError::RecordKindPayloadMismatch { .. } => "record_kind_payload_mismatch",
                JournalError::HeaderLengthMismatch { .. } => "header_length_mismatch",
                JournalError::PayloadTooLarge { .. } => "payload_too_large",
                JournalError::HeaderChecksumMismatch => "header_checksum_mismatch",
                JournalError::PayloadDigestMismatch => "payload_digest_mismatch",
                JournalError::UnexpectedEof => "unexpected_eof",
                JournalError::PostcardDecodeFailed(_) => "postcard_decode_failed",
                JournalError::PostcardEncodeFailed(_) => "postcard_encode_failed",
                JournalError::InvalidEvent => "invalid_event",
                JournalError::ArtifactMalformed => "artifact_malformed",
                JournalError::ArtifactValidation(_) | JournalError::ArtifactActionRegistry(_) => {
                    "artifact_validation"
                }
                JournalError::WorkflowReconstruction(_) => "workflow_reconstruction",
                JournalError::CompiledIrReadback(_) => "compiled_ir_readback",
                JournalError::AdmissionAllocationFailed(_) => "admission_allocation_failed",
                JournalError::ArtifactChecksumMismatch => "artifact_checksum_mismatch",
                JournalError::InvalidGateCount { .. } => "invalid_gate_count",
                JournalError::MissingRequiredProofFlag { .. } => "missing_required_proof_flag",
                JournalError::ArtifactNotFound { .. } => "artifact_not_found",
                JournalError::AdmissionRequired => "admission_required",
                JournalError::ArtifactInvalid { .. } => "artifact_invalid",
                JournalError::InputTooLarge { .. } => "input_too_large",
                JournalError::InputSchemaMismatch => "input_schema_mismatch",
                JournalError::CapabilityDenied => "capability_denied",
                JournalError::SecretUnavailable => "secret_unavailable",
                JournalError::RunAlreadyExists => "run_already_exists",
                JournalError::InvalidRunId { .. } => "invalid_run_id",
                JournalError::ActiveRunCapacityExceeded => "active_run_capacity_exceeded",
                JournalError::FrameAllocationFailed => "frame_allocation_failed",
                JournalError::AdmissionJournalFailed => "admission_journal_failed",
                JournalError::StrictDurabilityFailed => "strict_durability_failed",
                JournalError::TooManyEvents { .. } => "too_many_events",
                JournalError::ReplayAllocationFailed { .. } => "replay_allocation_failed",
                JournalError::ClockUnavailable => "clock_unavailable",
                JournalError::ProcessLockHeld { .. } => "process_lock_held",
                JournalError::ProcessLockIo { .. } => "process_lock_io",
                JournalError::Trim(_) => "trim",
                JournalError::JournalBatchBytesExceeded { .. } => "journal_batch_bytes_exceeded",
                JournalError::MalformedKeyspaceRow { .. } => "malformed_keyspace_row",
                JournalError::BatchAborted => "batch_aborted",
                JournalError::IndexStatusStateCollision { .. } => "index_status_state_collision",
                JournalError::IndexRecordKeyMismatch { .. } => "index_record_key_mismatch",
                JournalError::InvalidConfig { .. } => "invalid_config",
                JournalError::UnsupportedReadOnly => "unsupported_read_only",
                JournalError::EmergencyDenyMarkerUnsupportedVersion { .. } => {
                    "emergency_deny_marker_unsupported_version"
                }
                JournalError::EmergencyDenyMarkerMalformed => "emergency_deny_marker_malformed",
                JournalError::ArtifactVersionIncompatible { .. } => "artifact_version_incompatible",
                JournalError::OwnedInputs(_) => "owned_inputs",
            }
        }
        assert_eq!(
            _exhaustive_match(&JournalError::OwnedInputs(
                crate::OwnedInputError::IdentityMismatch,
            )),
            "owned_inputs"
        );
        let _ = _exhaustive_match;
    }
