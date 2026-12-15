#[test]
fn workflow_source_rejects_digest_mismatch() -> crate::test_assertions::TestResult {
    let (_temp, journal) = temp_journal()?;
    let source = b"workflow: real content".to_vec();
    let wrong_digest = WorkflowDigest::from_bytes([0xFF; DIGEST_BYTES]);
    let record = WorkflowSourceRecord {
        digest: wrong_digest,
        source,
    };
    let result = journal.put_workflow_source(&record);
    check_condition!(
        matches!(result, Err(JournalError::PayloadDigestMismatch)),
        "wrong digest must be rejected, got {:?}",
        result
    );
    Ok(())
}

#[test]
fn workflow_source_accepts_large_valid_payload() -> crate::test_assertions::TestResult {
    let (_temp, journal) = temp_journal()?;
    let source = vec![0x41u8; 65536];
    let digest = WorkflowDigest::from_bytes(blake3::hash(&source).into());
    let record = WorkflowSourceRecord {
        digest,
        source: source.clone(),
    };
    journal.put_workflow_source(&record)?;
    let loaded = journal.workflow_source(digest)?;
    let Some(found) = loaded else {
        return Err("large workflow source should be found".into());
    };
    check_assert_eq!(found.source.len(), source.len());
    check_assert_eq!(found.source, source);
    Ok(())
}

#[test]
fn workflow_source_stores_multiple_distinct_digests() -> crate::test_assertions::TestResult {
    let (_temp, journal) = temp_journal()?;
    let source_a = b"workflow: a".to_vec();
    let source_b = b"workflow: b".to_vec();
    let digest_a = WorkflowDigest::from_bytes(blake3::hash(&source_a).into());
    let digest_b = WorkflowDigest::from_bytes(blake3::hash(&source_b).into());
    let record_a = WorkflowSourceRecord {
        digest: digest_a,
        source: source_a.clone(),
    };
    let record_b = WorkflowSourceRecord {
        digest: digest_b,
        source: source_b.clone(),
    };
    journal.put_workflow_source(&record_a)?;
    journal.put_workflow_source(&record_b)?;
    let loaded_a = journal.workflow_source(digest_a)?.ok_or("A present")?;
    let loaded_b = journal.workflow_source(digest_b)?.ok_or("B present")?;
    check_assert_eq!(loaded_a.source, source_a);
    check_assert_eq!(loaded_b.source, source_b);
    Ok(())
}

#[test]
fn snapshot_multiple_sequences_same_run() -> crate::test_assertions::TestResult {
    let (_temp, journal) = temp_journal()?;
    let run = RunId::new(100);
    let workflow = WorkflowDigest::from_bytes([0xAA; DIGEST_BYTES]);
    for seq_val in 0u64..5 {
        let snapshot = RunSnapshot {
            run,
            seq: EventSeq::new(seq_val),
            workflow,
            slots: vec![u8::try_from(seq_val)?],
            taint: vec![],
        };
        journal.put_snapshot(&snapshot)?;
    }
    for seq_val in 0u64..5 {
        let loaded = journal
            .snapshot(run, EventSeq::new(seq_val))?
            .ok_or("should be present")?;
        check_assert_eq!(loaded.seq, EventSeq::new(seq_val));
        check_assert_eq!(loaded.slots, vec![u8::try_from(seq_val)?]);
    }
    Ok(())
}

#[test]
fn snapshot_returns_none_for_missing_sequence() -> crate::test_assertions::TestResult {
    let (_temp, journal) = temp_journal()?;
    let run = RunId::new(101);
    let workflow = WorkflowDigest::from_bytes([0; DIGEST_BYTES]);
    let snap0 = RunSnapshot {
        run,
        seq: EventSeq::new(0),
        workflow,
        slots: vec![],
        taint: vec![],
    };
    let snap5 = RunSnapshot {
        run,
        seq: EventSeq::new(5),
        workflow,
        slots: vec![5u8],
        taint: vec![],
    };
    journal.put_snapshot(&snap0)?;
    journal.put_snapshot(&snap5)?;
    let result = journal.snapshot(run, EventSeq::new(3))?;
    check_assert_eq!(result, None, "missing snapshot seq should return None");
    check_condition!(journal.snapshot(run, EventSeq::new(0))?.is_some());
    check_condition!(journal.snapshot(run, EventSeq::new(5))?.is_some());
    Ok(())
}

#[test]
fn snapshot_preserves_large_slots_and_taint() -> crate::test_assertions::TestResult {
    let (_temp, journal) = temp_journal()?;
    let run = RunId::new(102);
    let workflow = WorkflowDigest::from_bytes([0x55; DIGEST_BYTES]);
    let slots = vec![0xAB_u8; 4096];
    let taint = vec![0x01_u8; 4096];
    let snapshot = RunSnapshot {
        run,
        seq: EventSeq::new(0),
        workflow,
        slots: slots.clone(),
        taint: taint.clone(),
    };
    journal.put_snapshot(&snapshot)?;
    let loaded = journal.snapshot(run, EventSeq::new(0))?.ok_or("present")?;
    check_assert_eq!(loaded.slots, slots);
    check_assert_eq!(loaded.taint, taint);
    Ok(())
}

#[test]
fn run_header_overwrite_updates_status() -> crate::test_assertions::TestResult {
    let (_temp, journal) = temp_journal()?;
    let run = RunId::new(999);
    let digest = WorkflowDigest::from_bytes([0x01; DIGEST_BYTES]);
    let original = RunHeaderRecord {
        run,
        workflow_id: WorkflowId::new(1),
        compiled_digest: digest,
        status: 1,
        accepted_at_ms: 100,
    };
    journal.put_run_header(&original)?;
    let updated = RunHeaderRecord {
        run,
        workflow_id: WorkflowId::new(1),
        compiled_digest: digest,
        status: 3,
        accepted_at_ms: 100,
    };
    journal.put_run_header(&updated)?;
    let loaded = journal.run_header(run)?.ok_or("present")?;
    check_assert_eq!(loaded.status, 3, "status should be updated to 3");
    check_assert_eq!(loaded.run, run);
    Ok(())
}

#[test]
fn run_headers_returns_all_headers_in_order() -> crate::test_assertions::TestResult {
    let (_temp, journal) = temp_journal()?;
    let digest = WorkflowDigest::from_bytes([0; DIGEST_BYTES]);
    for run_id in [30u64, 10u64, 20u64] {
        let record = RunHeaderRecord {
            run: RunId::new(run_id),
            workflow_id: WorkflowId::new(u32::try_from(run_id)?),
            compiled_digest: digest,
            status: 1,
            accepted_at_ms: run_id,
        };
        journal.put_run_header(&record)?;
    }
    let headers = journal.run_headers()?;
    check_assert_eq!(headers.len(), 3, "should have 3 headers");
    let run_ids: Vec<u64> = headers.iter().map(|h| h.run.get()).collect();
    let mut sorted = run_ids.clone();
    sorted.sort();
    check_assert_eq!(run_ids, sorted, "headers should be in key order");
    Ok(())
}

#[test]
fn append_queued_unfsynced_allows_idempotent_duplicate() -> crate::test_assertions::TestResult {
    let (_temp, journal) = temp_journal()?;
    let run = RunId::new(1100);
    let event = make_event(run, 0);
    journal.append_queued_unfsynced(&event)?;
    let result = journal.append_queued_unfsynced(&event);
    check_condition!(
        result.is_ok(),
        "idempotent duplicate of same event should succeed, got {:?}",
        result
    );
    Ok(())
}

#[test]
fn append_queued_unfsynced_rejects_different_duplicate() -> crate::test_assertions::TestResult {
    let (_temp, journal) = temp_journal()?;
    let run = RunId::new(1101);
    let event_a = make_event(run, 0);
    let mut event_b = make_event(run, 0);
    if let JournalEvent::RunAccepted {
        ref mut workflow, ..
    } = event_b
    {
        *workflow = WorkflowDigest::from_bytes([0xFF; DIGEST_BYTES]);
    }
    journal.append_queued_unfsynced(&event_a)?;
    let result = journal.append_queued_unfsynced(&event_b);
    check_condition!(
        matches!(result, Err(JournalError::DuplicateEvent { .. })),
        "different event at same run/seq must be rejected, got {:?}",
        result
    );
    Ok(())
}

#[test]
fn events_for_run_with_many_events() -> crate::test_assertions::TestResult {
    let (_temp, journal) = temp_journal()?;
    let run = RunId::new(1200);
    let count: u64 = 100;
    let events: Vec<JournalEvent> = (0..count)
        .map(|i| {
            Ok(JournalEvent::StepStarted {
                run,
                seq: EventSeq::new(i),
                step: StepIdx::new(u16::try_from(i)?),
                attempt: 1,
            })
        })
        .collect::<Result<_, std::num::TryFromIntError>>()
        .map_err(|e| e.to_string())?;
    journal.append_strict_batch(&events)?;
    let replayed = journal.events_for_run(run)?;
    check_assert_eq!(replayed.len(), usize::try_from(count)?);
    for (i, event) in replayed.iter().enumerate() {
        check_assert_eq!(event.seq().get(), u64::try_from(i)?);
        check_assert_eq!(event.run_id(), run);
    }
    Ok(())
}

#[test]
fn status_index_stores_and_scans_markers() -> crate::test_assertions::TestResult {
    let (_temp, journal) = temp_journal()?;
    let run_a = RunId::new(2000);
    let run_b = RunId::new(2001);
    journal.put_status_index(IndexStatusState::Active, 1000, run_a)?;
    journal.put_status_index(IndexStatusState::Completed, 2000, run_a)?;
    journal.put_status_index(IndexStatusState::Active, 3000, run_b)?;
    let mut count = 0usize;
    for item in journal.index_status.iter() {
        check_condition!(item.key().is_ok());
        count = count.saturating_add(1);
    }
    check_assert_eq!(count, 3, "should have 3 status index markers");
    Ok(())
}

#[test]
fn workflow_index_stores_markers() -> crate::test_assertions::TestResult {
    let (_temp, journal) = temp_journal()?;
    let wf1 = WorkflowId::new(1);
    let wf2 = WorkflowId::new(2);
    let run_a = RunId::new(3000);
    let run_b = RunId::new(3001);
    journal.put_workflow_index(wf1, run_a)?;
    journal.put_workflow_index(wf1, run_b)?;
    journal.put_workflow_index(wf2, run_a)?;
    let mut count = 0usize;
    for item in journal.index_workflow.iter() {
        check_condition!(item.key().is_ok());
        count = count.saturating_add(1);
    }
    check_assert_eq!(count, 3, "should have 3 workflow index markers");
    Ok(())
}

#[test]
fn action_index_stores_markers() -> crate::test_assertions::TestResult {
    let (_temp, journal) = temp_journal()?;
    let action1 = vb_core::ActionId::new(10);
    let action2 = vb_core::ActionId::new(20);
    let run = RunId::new(4000);
    let step_a = StepIdx::new(1);
    let step_b = StepIdx::new(2);
    journal.put_action_index(action1, run, step_a)?;
    journal.put_action_index(action1, run, step_b)?;
    journal.put_action_index(action2, run, step_a)?;
    let mut count = 0usize;
    for item in journal.index_action.iter() {
        check_condition!(item.key().is_ok());
        count = count.saturating_add(1);
    }
    check_assert_eq!(count, 3, "should have 3 action index markers");
    Ok(())
}

#[test]
fn batch_commits_across_multiple_keyspaces() -> crate::test_assertions::TestResult {
    let (_temp, journal) = temp_journal()?;
    let run = RunId::new(5000);
    let digest = WorkflowDigest::from_bytes([0xCC; DIGEST_BYTES]);

    let source = b"batch workflow".to_vec();
    let source_digest = WorkflowDigest::from_bytes(blake3::hash(&source).into());
    let workflow_record = WorkflowSourceRecord {
        digest: source_digest,
        source,
    };

    let ir = b"batch ir".to_vec();
    let ir_digest = WorkflowDigest::from_bytes(blake3::hash(&ir).into());
    let ir_record = CompiledIrRecord {
        digest: ir_digest,
        ir,
    };

    let header = RunHeaderRecord {
        run,
        workflow_id: WorkflowId::new(42),
        compiled_digest: digest,
        status: 1,
        accepted_at_ms: 9000,
    };

    let event = JournalEvent::RunAccepted {
        run,
        seq: EventSeq::new(0),
        workflow: source_digest,
    };

    let payload = vec![0xBB];
    let blob_digest: [u8; DIGEST_BYTES] = blake3::hash(&payload).into();
    let blob_record = BlobRecord {
        digest: blob_digest,
        bytes: payload,
    };

    {
        let mut batch = journal.batch();
        batch.put_workflow_source(&workflow_record)?;
        batch.put_compiled_ir(&ir_record)?;
        batch.put_run_header(&header)?;
        batch.append_event(&event)?;
        batch.put_blob(&blob_record)?;
        batch.put_status_index(IndexStatusState::Submitted, 100, run)?;
        batch.put_workflow_index(WorkflowId::new(42), run)?;
        batch.put_action_index(vb_core::ActionId::new(1), run, StepIdx::new(0))?;
        check_assert_eq!(batch.len(), 8, "batch should contain 8 operations");
        check_condition!(!batch.is_empty(), "batch should not be empty");
        batch.commit()?;
    }

    check_condition!(journal.workflow_source(source_digest)?.is_some());
    check_condition!(journal.compiled_ir(ir_digest)?.is_some());
    check_condition!(journal.run_header(run)?.is_some());
    let replayed = journal.events_for_run(run)?;
    check_assert_eq!(replayed.len(), 1);
    check_condition!(journal.blob(blob_digest)?.is_some());
    Ok(())
}

#[test]
fn batch_rejects_workflow_source_with_wrong_digest() -> crate::test_assertions::TestResult {
    let (_temp, journal) = temp_journal()?;
    let source = b"real content".to_vec();
    let wrong_digest = WorkflowDigest::from_bytes([0xFF; DIGEST_BYTES]);
    let record = WorkflowSourceRecord {
        digest: wrong_digest,
        source,
    };
    let mut batch = journal.batch();
    let result = batch.put_workflow_source(&record);
    check_condition!(
        matches!(result, Err(JournalError::PayloadDigestMismatch)),
        "batch should reject digest mismatch, got {:?}",
        result
    );
    Ok(())
}

#[test]
fn batch_rejects_blob_with_wrong_digest() -> crate::test_assertions::TestResult {
    let (_temp, journal) = temp_journal()?;
    let payload = vec![1, 2, 3];
    let wrong_digest: [u8; DIGEST_BYTES] = [0xFF; DIGEST_BYTES];
    let record = BlobRecord {
        digest: wrong_digest,
        bytes: payload,
    };
    let mut batch = journal.batch();
    let result = batch.put_blob(&record);
    check_condition!(
        matches!(result, Err(JournalError::PayloadDigestMismatch)),
        "batch should reject blob digest mismatch, got {:?}",
        result
    );
    Ok(())
}

#[test]
fn batch_empty_commit_succeeds() -> crate::test_assertions::TestResult {
    let (_temp, journal) = temp_journal()?;
    let batch = journal.batch();
    check_condition!(batch.is_empty(), "new batch should be empty");
    check_assert_eq!(batch.len(), 0, "new batch length should be 0");
    batch.commit()?;
    Ok(())
}

#[test]
fn batch_with_strict_durability() -> crate::test_assertions::TestResult {
    let (_temp, journal) = temp_journal()?;
    let run = RunId::new(5001);
    let header = RunHeaderRecord {
        run,
        workflow_id: WorkflowId::new(1),
        compiled_digest: WorkflowDigest::from_bytes([0; DIGEST_BYTES]),
        status: 0,
        accepted_at_ms: 1,
    };
    let batch = journal.batch();
    let mut batch = batch.strict();
    batch.put_run_header(&header)?;
    batch.commit()?;
    check_condition!(journal.run_header(run)?.is_some());
    Ok(())
}
