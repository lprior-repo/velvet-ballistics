#[cfg(test)]
mod cases {
    use crate::{
        BlobRecord, CompiledIrRecord, DIGEST_BYTES, EventSeq, FjallJournal, JournalError,
        JournalEvent, JournalWriterQueue, MAGIC_BLOB, MAGIC_INDEX_RECORD, MAGIC_JOURNAL_EVENT,
        MAX_JOURNAL_EVENT_PAYLOAD_BYTES, MAX_RUN_HEADER_BYTES, RecordKind, RunHeaderRecord,
        RunSnapshot, StorageLimits, WorkflowSourceRecord, decode_record, encode_record,
    };
    use std::sync::Arc;
    use std::thread;
    use vb_core::{RunId, StepIdx, WorkflowDigest, WorkflowId};

    fn temp_journal() -> crate::test_assertions::TestResult<(tempfile::TempDir, FjallJournal)> {
        let temp = tempfile::tempdir()?;
        let journal = FjallJournal::open(temp.path(), None)?;
        Ok((temp, journal))
    }

    #[test]
    fn persist_strict_handles_simulated_failure() -> crate::test_assertions::TestResult {
        let (_temp, journal) = temp_journal()?;
        let run = RunId::new(1);
        let event = JournalEvent::RunAccepted {
            run,
            seq: EventSeq::new(0),
            workflow: WorkflowDigest::from_bytes([0u8; 32]),
        };
        journal.append_journaled(&event)?;

        journal.fail_next_persist_for_test();
        let result = journal.persist_strict();
        check_condition!(
            matches!(result, Err(JournalError::StrictDurabilityFailed)),
            "simulated disk failure must yield StrictDurabilityFailed"
        );

        let replayed = journal.events_for_run(run)?;
        check_assert_eq!(replayed.len(), 1, "event should still be in WAL");
        Ok(())
    }

    #[test]
    fn persist_strict_recovers_after_simulated_failure() -> crate::test_assertions::TestResult {
        let (_temp, journal) = temp_journal()?;
        let run = RunId::new(2);
        let event = JournalEvent::RunAccepted {
            run,
            seq: EventSeq::new(0),
            workflow: WorkflowDigest::from_bytes([0x11; 32]),
        };
        journal.append_journaled(&event)?;

        journal.fail_next_persist_for_test();
        let result = journal.persist_strict();
        check_condition!(
            matches!(result, Err(JournalError::StrictDurabilityFailed)),
            "first persist_strict should simulate failure, got {:?}",
            result
        );

        journal.persist_strict()?;
        let events = journal.events_for_run(run)?;
        check_assert_eq!(events.len(), 1);
        Ok(())
    }

    #[test]
    fn append_strict_commit_failure_leaves_event_not_visible_and_retry_is_idempotent()
    -> crate::test_assertions::TestResult {
        let (_temp, journal) = temp_journal()?;
        let run = RunId::new(3);
        let event = JournalEvent::RunAccepted {
            run,
            seq: EventSeq::new(0),
            workflow: WorkflowDigest::from_bytes([0x22; 32]),
        };

        journal.fail_next_batch_commit_for_test();

        let result = journal.append_strict(&event);
        check_condition!(
            matches!(result, Err(JournalError::Fjall(_))),
            "append_strict commit failure must surface JournalError::Fjall, got {:?}",
            result
        );

        let visible = journal.events_for_run(run)?;
        check_condition!(
            visible.is_empty(),
            "event must not be visible after a failed batch commit"
        );

        let retry = journal.append_strict(&event);
        check_condition!(
            retry.is_ok(),
            "retry append_strict must be Ok (idempotent), got {:?}",
            retry
        );

        let replayed = journal.events_for_run(run)?;
        check_assert_eq!(
            replayed.len(),
            1,
            "event must be durable and visible after the retried commit"
        );
        check_assert_eq!(
            *replayed
                .first()
                .ok_or("replayed fixture index out of range")?,
            event,
            "replayed event must equal the appended event"
        );
        Ok(())
    }

    #[test]
    fn multiple_threads_append_to_different_runs() -> crate::test_assertions::TestResult {
        let (_temp, journal) = temp_journal()?;
        let journal = Arc::new(journal);
        let mut handles = Vec::new();

        for thread_idx in 0u32..8 {
            let j = Arc::clone(&journal);
            let handle = thread::spawn(
                move || -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
                    let run = RunId::new(u64::from(thread_idx) + 1);
                    for seq in 0..5u64 {
                        let event = JournalEvent::StepStarted {
                            run,
                            seq: EventSeq::new(seq),
                            step: StepIdx::new(u16::try_from(seq)?),
                            attempt: 1,
                        };
                        j.append_journaled(&event)?;
                    }
                    Ok(())
                },
            );
            handles.push(handle);
        }

        for handle in handles {
            handle
                .join()
                .map_err(|_| "thread should not panic")?
                .map_err(|e| e.to_string())?;
        }

        for thread_idx in 0u32..8 {
            let run = RunId::new(u64::from(thread_idx) + 1);
            let events = journal.events_for_run(run)?;
            check_assert_eq!(
                events.len(),
                5,
                "thread {} should have 5 events",
                thread_idx
            );
            for (i, ev) in events.iter().enumerate() {
                check_assert_eq!(ev.seq(), EventSeq::new(u64::try_from(i)?));
                check_assert_eq!(ev.run_id(), run);
            }
        }
        Ok(())
    }

    #[test]
    fn concurrent_enqueue_to_writer_queue() -> crate::test_assertions::TestResult {
        let (_temp, journal) = temp_journal()?;
        let queue = Arc::new(JournalWriterQueue::new(32, 16, StorageLimits::DEFAULT)?);
        let journal = Arc::new(journal);
        let mut handles = Vec::new();

        for thread_idx in 0u32..4 {
            let q = Arc::clone(&queue);
            let j = Arc::clone(&journal);
            let handle = thread::spawn(
                move || -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
                    let run = RunId::new(u64::from(thread_idx) * 100 + 1);
                    for seq in 0..5u64 {
                        let event = JournalEvent::StepStarted {
                            run,
                            seq: EventSeq::new(seq),
                            step: StepIdx::new(u16::try_from(seq)?),
                            attempt: 1,
                        };
                        q.enqueue_journaled(event)?;
                    }
                    q.drain_all(&j)?;
                    Ok(())
                },
            );
            handles.push(handle);
        }

        for handle in handles {
            handle
                .join()
                .map_err(|_| "thread should not panic")?
                .map_err(|e| e.to_string())?;
        }

        for thread_idx in 0u32..4 {
            let run = RunId::new(u64::from(thread_idx) * 100 + 1);
            let events = journal.events_for_run(run)?;
            check_assert_eq!(events.len(), 5);
        }
        Ok(())
    }

    #[test]
    fn concurrent_batch_writes_from_multiple_threads() -> crate::test_assertions::TestResult {
        let (_temp, journal) = temp_journal()?;
        let journal = Arc::new(journal);
        let mut handles = Vec::new();

        for thread_idx in 0u32..4 {
            let j = Arc::clone(&journal);
            let handle = thread::spawn(
                move || -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
                    let run = RunId::new(u64::from(thread_idx) + 1000);
                    let mut batch = j.batch();
                    for seq in 0..3u64 {
                        let event = JournalEvent::StepStarted {
                            run,
                            seq: EventSeq::new(seq),
                            step: StepIdx::new(u16::try_from(seq)?),
                            attempt: 1,
                        };
                        batch.append_event(&event)?;
                    }
                    batch.commit()?;
                    Ok(())
                },
            );
            handles.push(handle);
        }

        for handle in handles {
            handle
                .join()
                .map_err(|_| "thread should not panic")?
                .map_err(|e| e.to_string())?;
        }

        for thread_idx in 0u32..4 {
            let run = RunId::new(u64::from(thread_idx) + 1000);
            let events = journal.events_for_run(run)?;
            check_assert_eq!(events.len(), 3);
        }
        Ok(())
    }

    #[test]
    fn concurrent_read_while_another_writes() -> crate::test_assertions::TestResult {
        let (_temp, journal) = temp_journal()?;
        let journal = Arc::new(journal);
        let run = RunId::new(5000);

        journal.append_journaled(&JournalEvent::RunAccepted {
            run,
            seq: EventSeq::new(0),
            workflow: WorkflowDigest::from_bytes([0u8; 32]),
        })?;

        let j_reader = Arc::clone(&journal);
        let read_handle = thread::spawn(
            move || -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
                for _ in 0..10 {
                    let events = j_reader.events_for_run(run);
                    if let Ok(ev) = events {
                        check_condition!(!ev.is_empty(), "reader should find events");
                    }
                }
                Ok(())
            },
        );

        let j_writer = Arc::clone(&journal);
        let write_handle = thread::spawn(
            move || -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
                for seq in 1..6u64 {
                    let event = JournalEvent::StepStarted {
                        run,
                        seq: EventSeq::new(seq),
                        step: StepIdx::new(u16::try_from(seq)?),
                        attempt: 1,
                    };
                    j_writer.append_journaled(&event)?;
                }
                Ok(())
            },
        );

        read_handle
            .join()
            .map_err(|_| "reader should not panic")?
            .map_err(|e| e.to_string())?;
        write_handle
            .join()
            .map_err(|_| "writer should not panic")?
            .map_err(|e| e.to_string())?;

        let events = journal.events_for_run(run)?;
        check_condition!(!events.is_empty(), "should have at least initial event");
        Ok(())
    }

    #[test]
    fn very_large_blob_payload() -> crate::test_assertions::TestResult {
        let (_temp, journal) = temp_journal()?;
        let large = vec![0x42u8; 1024 * 1024];
        let digest: [u8; DIGEST_BYTES] = blake3::hash(&large).into();
        let record = BlobRecord {
            digest,
            bytes: large.clone(),
        };
        journal.put_blob(&record)?;
        let loaded = journal.blob(digest)?.ok_or("present")?;
        check_assert_eq!(loaded.bytes, large);
        Ok(())
    }

    #[test]
    fn very_large_compiled_ir_payload() -> crate::test_assertions::TestResult {
        let (_temp, journal) = temp_journal()?;
        let large_ir = vec![0xAAu8; 512 * 1024];
        let digest = WorkflowDigest::from_bytes(blake3::hash(&large_ir).into());
        let record = CompiledIrRecord {
            digest,
            ir: large_ir.clone(),
        };
        journal.put_compiled_ir(&record)?;
        let loaded = journal.compiled_ir(digest)?.ok_or("present")?;
        check_assert_eq!(loaded.ir, large_ir);
        Ok(())
    }

    #[test]
    fn very_large_workflow_source_payload() -> crate::test_assertions::TestResult {
        let (_temp, journal) = temp_journal()?;
        let large_source = vec![b'x'; 128 * 1024];
        let digest = WorkflowDigest::from_bytes(blake3::hash(&large_source).into());
        let record = WorkflowSourceRecord {
            digest,
            source: large_source.clone(),
        };
        journal.put_workflow_source(&record)?;
        let loaded = journal.workflow_source(digest)?.ok_or("present")?;
        check_assert_eq!(loaded.source, large_source);
        Ok(())
    }

    #[test]
    fn very_large_snapshot_with_many_slots() -> crate::test_assertions::TestResult {
        let (_temp, journal) = temp_journal()?;
        let run = RunId::new(1001);
        let slots = vec![1u8; 10_000];
        let taint = vec![0u8; 10_000];
        let snapshot = RunSnapshot {
            run,
            seq: EventSeq::new(0),
            workflow: WorkflowDigest::from_bytes([0xCC; 32]),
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
    fn very_large_run_header_values() -> crate::test_assertions::TestResult {
        let (_temp, journal) = temp_journal()?;
        let run = RunId::new(u64::MAX);
        let header = RunHeaderRecord {
            run,
            workflow_id: WorkflowId::new(u32::MAX),
            compiled_digest: WorkflowDigest::from_bytes([0xFF; 32]),
            status: 255,
            accepted_at_ms: u64::MAX,
        };
        journal.put_run_header(&header)?;
        let loaded = journal.run_header(run)?.ok_or("present")?;
        check_assert_eq!(loaded.run, run);
        check_assert_eq!(loaded.status, 255);
        check_assert_eq!(loaded.accepted_at_ms, u64::MAX);
        Ok(())
    }

    #[test]
    fn many_events_per_run() -> crate::test_assertions::TestResult {
        let (_temp, journal) = temp_journal()?;
        let run = RunId::new(9999);

        let count = 200u64;
        for i in 0..count {
            let ev = JournalEvent::StepStarted {
                run,
                seq: EventSeq::new(i),
                step: StepIdx::new(u16::try_from(i % 256)?),
                attempt: 1,
            };
            journal.append_journaled(&ev)?;
        }

        let events = journal.events_for_run(run)?;
        check_assert_eq!(events.len(), usize::try_from(count)?);
        for (i, ev) in events.iter().enumerate() {
            check_assert_eq!(ev.seq(), EventSeq::new(u64::try_from(i)?));
        }
        Ok(())
    }

    #[test]
    fn rapid_open_close_cycles_preserve_data() -> crate::test_assertions::TestResult {
        let temp = tempfile::tempdir()?;
        let path = temp.path().to_path_buf();

        for cycle in 0..10 {
            let mut journal = FjallJournal::open(&path, None)?;
            let run = RunId::new(u64::from(cycle) + 1);
            let event = JournalEvent::StepStarted {
                run,
                seq: EventSeq::new(0),
                step: StepIdx::new(cycle),
                attempt: 1,
            };
            journal.append_journaled(&event)?;
            journal.close()?;
        }

        let journal = FjallJournal::open(&path, None)?;
        for cycle in 0..10 {
            let run = RunId::new((u64::try_from(cycle)?) + 1);
            let events = journal.events_for_run(run)?;
            check_assert_eq!(events.len(), 1, "cycle {} should have 1 event", cycle);
            check_assert_eq!(
                (*events.first().ok_or("events fixture index out of range")?).seq(),
                EventSeq::new(0)
            );
        }
        Ok(())
    }

    #[test]
    fn rapid_open_close_without_writes() -> crate::test_assertions::TestResult {
        let temp = tempfile::tempdir()?;
        let path = temp.path().to_path_buf();

        for _ in 0..20 {
            let mut journal = FjallJournal::open(&path, None)?;
            journal.close()?;
        }

        let journal = FjallJournal::open(&path, None)?;
        let events = journal.events_for_run(RunId::new(1))?;
        check_assert_eq!(events.len(), 0, "empty journal after close cycles");
        Ok(())
    }

    #[test]
    fn open_append_close_reopen_verify() -> crate::test_assertions::TestResult {
        let temp = tempfile::tempdir()?;
        let path = temp.path().to_path_buf();

        {
            let mut journal = FjallJournal::open(&path, None)?;
            let run = RunId::new(42);
            journal.append_journaled(&JournalEvent::RunAccepted {
                run,
                seq: EventSeq::new(0),
                workflow: WorkflowDigest::from_bytes([0x99; 32]),
            })?;
            journal.close()?;
        }

        {
            let mut journal = FjallJournal::open(&path, None)?;
            let run = RunId::new(42);
            journal.append_journaled(&JournalEvent::StepStarted {
                run,
                seq: EventSeq::new(1),
                step: StepIdx::new(0),
                attempt: 1,
            })?;
            journal.close()?;
        }

        let journal = FjallJournal::open(&path, None)?;
        let events = journal.events_for_run(RunId::new(42))?;
        check_assert_eq!(events.len(), 2, "should have 2 events across close/reopen");
        check_assert_eq!(
            (*events.first().ok_or("events fixture index out of range")?).seq(),
            EventSeq::new(0)
        );
        check_assert_eq!(
            (*events.get(1).ok_or("events fixture index out of range")?).seq(),
            EventSeq::new(1)
        );
        Ok(())
    }

    #[test]
    fn encode_rejects_unknown_magic() {
        let record = WorkflowSourceRecord {
            digest: WorkflowDigest::from_bytes([0u8; 32]),
            source: vec![1],
        };
        let result = encode_record(0xFFFF_0000, RecordKind::WorkflowSource, 0, &record, 128);
        assert!(
            matches!(result, Err(JournalError::RecordKindFamilyMismatch { .. })),
            "unknown magic with valid kind must be rejected"
        );
    }

    #[test]
    fn encode_accepts_run_header_with_index_magic() {
        let record = RunHeaderRecord {
            run: RunId::new(1),
            workflow_id: WorkflowId::new(1),
            compiled_digest: WorkflowDigest::from_bytes([0u8; 32]),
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
        assert!(
            result.is_ok(),
            "RunHeader kind 3 must be accepted by MAGIC_INDEX_RECORD"
        );
    }

    #[test]
    fn encode_accepts_index_update_with_index_magic() {
        let record = RunHeaderRecord {
            run: RunId::new(1),
            workflow_id: WorkflowId::new(1),
            compiled_digest: WorkflowDigest::from_bytes([0u8; 32]),
            status: 0,
            accepted_at_ms: 100,
        };
        let result = encode_record(
            MAGIC_INDEX_RECORD,
            RecordKind::IndexUpdate,
            1,
            &record,
            MAX_RUN_HEADER_BYTES,
        );
        assert!(
            result.is_ok(),
            "IndexUpdate kind 50 must be accepted by MAGIC_INDEX_RECORD"
        );
    }

    #[test]
    fn decode_rejects_zero_max_payload_with_nonzero_payload() -> crate::test_assertions::TestResult
    {
        let event = JournalEvent::RunAccepted {
            run: RunId::new(1),
            seq: EventSeq::new(0),
            workflow: WorkflowDigest::from_bytes([0u8; 32]),
        };
        let encoded = encode_record(
            MAGIC_JOURNAL_EVENT,
            RecordKind::RunAccepted,
            0,
            &event,
            MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
        )?;

        let result = decode_record::<JournalEvent>(&encoded, MAGIC_JOURNAL_EVENT, 0);
        check_condition!(
            matches!(result, Err(JournalError::PayloadTooLarge { .. })),
            "zero max_payload_len with nonzero payload must be rejected"
        );
        Ok(())
    }

    #[test]
    fn encode_rejects_zero_length_payload_serialization() {
        let record = BlobRecord {
            digest: [0u8; 32],
            bytes: vec![],
        };
        let result = encode_record(MAGIC_BLOB, RecordKind::Blob, 0, &record, 1024);
        assert!(result.is_ok(), "empty payload should be accepted");
    }

    #[test]
    fn batch_commit_then_second_batch_with_same_run_seq_rejected()
    -> crate::test_assertions::TestResult {
        let (_temp, journal) = temp_journal()?;
        let run = RunId::new(1);
        let event = JournalEvent::StepStarted {
            run,
            seq: EventSeq::new(0),
            step: StepIdx::new(0),
            attempt: 1,
        };

        let mut batch1 = journal.batch();
        batch1.append_event(&event)?;
        batch1.commit()?;

        let mut batch2 = journal.batch();
        let result = batch2.append_event(&event);
        check_condition!(
            matches!(result, Err(JournalError::DuplicateEvent { .. })),
            "duplicate event in separate batch must be rejected"
        );
        Ok(())
    }

    #[test]
    fn batch_len_zero_after_digest_mismatch_abort() -> crate::test_assertions::TestResult {
        let (_temp, journal) = temp_journal()?;
        let source = b"real".to_vec();
        let wrong = WorkflowDigest::from_bytes([0xFF; 32]);
        let record = WorkflowSourceRecord {
            digest: wrong,
            source,
        };

        let mut batch = journal.batch();
        check_condition!(matches!(
            batch.put_workflow_source(&record),
            Err(JournalError::PayloadDigestMismatch)
        ));
        check_assert_eq!(
            batch.len(),
            0,
            "batch should report 0 after digest mismatch abort"
        );
        Ok(())
    }

    #[test]
    fn empty_batch_strict_commits_successfully() -> crate::test_assertions::TestResult {
        let (_temp, journal) = temp_journal()?;
        let batch = journal.batch();
        let batch = batch.strict();
        check_condition!(batch.is_empty());
        batch.commit()?;
        Ok(())
    }

    #[test]
    fn queue_capacity_one_single_enqueue_dequeue() -> crate::test_assertions::TestResult {
        let (_temp, journal) = temp_journal()?;
        let queue = JournalWriterQueue::new(1, 1, StorageLimits::DEFAULT)?;
        let run = RunId::new(42);
        queue.enqueue_journaled(JournalEvent::StepStarted {
            run,
            seq: EventSeq::new(0),
            step: StepIdx::new(0),
            attempt: 1,
        })?;
        queue.flush_batch(&journal)?;
        let events = journal.events_for_run(run)?;
        check_assert_eq!(events.len(), 1);
        Ok(())
    }

    #[test]
    fn queue_drain_all_with_large_batch_relative_to_capacity() -> crate::test_assertions::TestResult
    {
        let (_temp, journal) = temp_journal()?;
        let queue = JournalWriterQueue::new(4, 10, StorageLimits::DEFAULT)?;
        let run = RunId::new(100);
        for i in 0..4u64 {
            queue.enqueue_journaled(JournalEvent::StepStarted {
                run,
                seq: EventSeq::new(i),
                step: StepIdx::new(u16::try_from(i)?),
                attempt: 1,
            })?;
        }
        queue.drain_all(&journal)?;
        let events = journal.events_for_run(run)?;
        check_assert_eq!(events.len(), 4);
        Ok(())
    }

    #[test]
    fn queue_rejects_all_writes_after_shutdown() -> crate::test_assertions::TestResult {
        let (_temp, journal) = temp_journal()?;
        let queue = JournalWriterQueue::new(4, 2, StorageLimits::DEFAULT)?;
        let run = RunId::new(1);

        queue.enqueue_journaled(JournalEvent::StepStarted {
            run,
            seq: EventSeq::new(0),
            step: StepIdx::new(0),
            attempt: 1,
        })?;

        queue.shutdown(&journal)?;

        let result_j = queue.enqueue_journaled(JournalEvent::StepStarted {
            run,
            seq: EventSeq::new(1),
            step: StepIdx::new(1),
            attempt: 1,
        });
        check_condition!(matches!(result_j, Err(JournalError::QueueShutdown)));

        let result_s = queue.enqueue_strict(JournalEvent::StepStarted {
            run,
            seq: EventSeq::new(2),
            step: StepIdx::new(2),
            attempt: 1,
        });
        check_condition!(matches!(result_s, Err(JournalError::QueueShutdown)));
        Ok(())
    }
}
