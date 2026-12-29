#[cfg(test)]
mod internal_tests {
    use super::super::*;
    use crate::{
        EventSeq, FjallJournal, JournalError, JournalEvent, constants::DIGEST_BYTES,
        types::StorageLimits,
    };
    use vb_core::{RunId, WorkflowDigest};

    fn temp_journal() -> crate::test_assertions::TestResult<(tempfile::TempDir, FjallJournal)> {
        let temp = tempfile::tempdir()?;
        let journal = FjallJournal::open(temp.path(), None)?;
        Ok((temp, journal))
    }

    fn make_event(run: RunId, seq: u64) -> JournalEvent {
        JournalEvent::RunAccepted {
            run,
            seq: EventSeq::new(seq),
            workflow: WorkflowDigest::from_bytes([0; DIGEST_BYTES]),
        }
    }

    #[test]
    fn new_rejects_zero_capacity() {
        let result = JournalWriterQueue::new(0, 4, StorageLimits::DEFAULT);
        assert!(
            matches!(result, Err(JournalError::QueueCapacity)),
            "zero capacity must yield QueueCapacity, got {:?}",
            result
        );
    }

    #[test]
    fn new_rejects_zero_batch_size() {
        let result = JournalWriterQueue::new(4, 0, StorageLimits::DEFAULT);
        assert!(
            matches!(result, Err(JournalError::QueueCapacity)),
            "zero batch size must yield QueueCapacity, got {:?}",
            result
        );
    }

    #[test]
    fn new_accepts_valid_capacity_and_batch() {
        let result = JournalWriterQueue::new(8, 4, StorageLimits::DEFAULT);
        assert!(result.is_ok(), "valid capacity and batch should succeed");
    }

    #[test]
    fn enqueue_rejects_when_at_capacity() -> crate::test_assertions::TestResult {
        let queue = JournalWriterQueue::new(2, 2, StorageLimits::DEFAULT)?;
        let run = RunId::new(1);
        let e0 = make_event(run, 0);
        let e1 = make_event(run, 1);
        let e2 = make_event(run, 2);

        queue.enqueue_journaled(e0)?;
        queue.enqueue_journaled(e1)?;
        let result = queue.enqueue_journaled(e2);
        check_condition!(
            matches!(result, Err(JournalError::QueueFull)),
            "enqueue beyond capacity must yield QueueFull, got {:?}",
            result
        );
        Ok(())
    }

    #[test]
    fn enqueue_at_exact_capacity_succeeds() -> crate::test_assertions::TestResult {
        let queue = JournalWriterQueue::new(3, 2, StorageLimits::DEFAULT)?;
        let run = RunId::new(1);
        for i in 0..3u64 {
            queue
                .enqueue_journaled(make_event(run, i))
                .map_err(|e| format!("enqueue {i} failed: {e}"))?;
        }
        let counts = queue.pending_profile_counts()?;
        check_assert_eq!(counts.journaled, 3);
        Ok(())
    }

    #[test]
    fn pending_profile_counts_tracks_journaled_events() -> crate::test_assertions::TestResult {
        let queue = JournalWriterQueue::new(4, 2, StorageLimits::DEFAULT)?;
        let run = RunId::new(10);
        queue.enqueue_journaled(make_event(run, 0))?;
        queue.enqueue_journaled(make_event(run, 1))?;

        let counts = queue.pending_profile_counts()?;
        check_assert_eq!(counts.journaled, 2, "should have 2 journaled events");
        check_assert_eq!(counts.strict, 0, "should have 0 strict events");
        Ok(())
    }

    #[test]
    fn pending_profile_counts_tracks_strict_events() -> crate::test_assertions::TestResult {
        let queue = JournalWriterQueue::new(4, 2, StorageLimits::DEFAULT)?;
        let run = RunId::new(20);
        queue.enqueue_strict(make_event(run, 0))?;
        queue.enqueue_strict(make_event(run, 1))?;

        let counts = queue.pending_profile_counts()?;
        check_assert_eq!(counts.journaled, 0, "should have 0 journaled events");
        check_assert_eq!(counts.strict, 2, "should have 2 strict events");
        Ok(())
    }

    #[test]
    fn pending_profile_counts_tracks_mixed_profiles() -> crate::test_assertions::TestResult {
        let queue = JournalWriterQueue::new(6, 3, StorageLimits::DEFAULT)?;
        let run = RunId::new(30);
        queue.enqueue_journaled(make_event(run, 0))?;
        queue.enqueue_strict(make_event(run, 1))?;
        queue.enqueue_journaled(make_event(run, 2))?;
        queue.enqueue_strict(make_event(run, 3))?;

        let counts = queue.pending_profile_counts()?;
        check_assert_eq!(counts.journaled, 2, "should have 2 journaled events");
        check_assert_eq!(counts.strict, 2, "should have 2 strict events");
        Ok(())
    }

    #[test]
    fn pending_profile_counts_empty_queue() -> crate::test_assertions::TestResult {
        let queue = JournalWriterQueue::new(4, 2, StorageLimits::DEFAULT)?;
        let counts = queue.pending_profile_counts()?;
        check_assert_eq!(counts.journaled, 0);
        check_assert_eq!(counts.strict, 0);
        Ok(())
    }

    #[test]
    fn shutdown_rejects_new_writes_after_call() -> crate::test_assertions::TestResult {
        let (_temp, journal) = temp_journal()?;
        let queue = JournalWriterQueue::new(4, 2, StorageLimits::DEFAULT)?;
        let run = RunId::new(40);
        queue.enqueue_journaled(make_event(run, 0))?;

        let report = queue.shutdown(&journal)?;
        check_condition!(report.drained > 0, "shutdown should drain pending events");

        let result = queue.enqueue_journaled(make_event(run, 1));
        check_condition!(
            matches!(result, Err(JournalError::QueueShutdown)),
            "enqueue after shutdown must yield QueueShutdown, got {:?}",
            result
        );
        Ok(())
    }

    #[test]
    fn shutdown_drains_all_pending_events() -> crate::test_assertions::TestResult {
        let (_temp, journal) = temp_journal()?;
        let queue = JournalWriterQueue::new(8, 2, StorageLimits::DEFAULT)?;
        let run = RunId::new(50);
        for i in 0..5u64 {
            queue
                .enqueue_journaled(make_event(run, i))
                .map_err(|e| format!("enqueue {i} failed: {e}"))?;
        }

        let report = queue.shutdown(&journal)?;
        check_assert_eq!(report.drained, 5, "shutdown should drain all 5 events");
        check_assert_eq!(report.written, 5, "shutdown should write all 5 events");

        let events = journal.events_for_run(run)?;
        check_assert_eq!(
            events.len(),
            5,
            "journal should contain 5 events after shutdown"
        );
        Ok(())
    }

    #[test]
    fn shutdown_on_empty_queue_succeeds_with_zero_drained() -> crate::test_assertions::TestResult {
        let (_temp, journal) = temp_journal()?;
        let queue = JournalWriterQueue::new(4, 2, StorageLimits::DEFAULT)?;

        let report = queue.shutdown(&journal)?;
        check_assert_eq!(report.drained, 0, "empty shutdown should drain 0");
        check_assert_eq!(report.written, 0, "empty shutdown should write 0");

        let result = queue.enqueue_journaled(make_event(RunId::new(1), 0));
        check_condition!(
            matches!(result, Err(JournalError::QueueShutdown)),
            "enqueue after shutdown must fail, got {:?}",
            result
        );
        Ok(())
    }

    #[test]
    fn flush_batch_on_empty_queue_returns_zero() -> crate::test_assertions::TestResult {
        let (_temp, journal) = temp_journal()?;
        let queue = JournalWriterQueue::new(4, 2, StorageLimits::DEFAULT)?;

        let report = queue.flush_batch(&journal)?;
        check_assert_eq!(report.drained, 0);
        check_assert_eq!(report.written, 0);
        Ok(())
    }

    #[test]
    fn flush_batch_drains_up_to_batch_size() -> crate::test_assertions::TestResult {
        let (_temp, journal) = temp_journal()?;
        let queue = JournalWriterQueue::new(8, 2, StorageLimits::DEFAULT)?;
        let run = RunId::new(60);
        for i in 0..5u64 {
            queue
                .enqueue_journaled(make_event(run, i))
                .map_err(|e| format!("enqueue {i} failed: {e}"))?;
        }

        let report = queue.flush_batch(&journal)?;
        check_assert_eq!(report.drained, 2, "first flush should drain batch_size (2)");
        check_assert_eq!(report.written, 2);

        let counts = queue.pending_profile_counts()?;
        check_assert_eq!(counts.journaled, 3, "should have 3 remaining events");
        Ok(())
    }

    #[test]
    fn drain_all_flushes_until_empty() -> crate::test_assertions::TestResult {
        let (_temp, journal) = temp_journal()?;
        let queue = JournalWriterQueue::new(8, 2, StorageLimits::DEFAULT)?;
        let run = RunId::new(70);
        for i in 0..5u64 {
            queue
                .enqueue_journaled(make_event(run, i))
                .map_err(|e| format!("enqueue {i} failed: {e}"))?;
        }

        let report = queue.drain_all(&journal)?;
        check_assert_eq!(report.drained, 5, "drain_all should drain all 5 events");
        check_assert_eq!(report.written, 5);

        let counts = queue.pending_profile_counts()?;
        check_assert_eq!(counts.journaled, 0, "queue should be empty after drain_all");
        Ok(())
    }

    #[test]
    fn batch_builder_full_cap_preserves_the_accepted_event() {
        let mut builder = BatchBuilder::with_capacity(1);
        let accepted = make_event(RunId::new(221), 0);
        let rejected = make_event(RunId::new(222), 1);
        assert!(builder.push(accepted.clone()).is_ok());
        assert_eq!(builder.as_slice(), std::slice::from_ref(&accepted));
        let result = builder.push(rejected.clone());
        assert!(matches!(result, Err(JournalError::QueueFull)));
        assert_eq!(builder.cap(), 1);
        assert_eq!(builder.len(), 1);
        assert!(!builder.is_empty());
        assert_eq!(builder.as_slice(), std::slice::from_ref(&accepted));
        let retried = builder.push(rejected);
        assert!(matches!(retried, Err(JournalError::QueueFull)));
        assert_eq!(builder.as_slice(), std::slice::from_ref(&accepted));
    }

    #[test]
    fn batch_builder_starts_empty() {
        let builder = BatchBuilder::new();
        assert!(builder.is_empty());
        assert_eq!(builder.len(), 0);
    }

    #[test]
    fn batch_builder_push_adds_events() -> crate::test_assertions::TestResult {
        let mut builder = BatchBuilder::new();
        let event = make_event(RunId::new(1), 0);
        builder.push(event.clone())?;
        check_condition!(!builder.is_empty());
        check_assert_eq!(builder.len(), 1);
        check_assert_eq!(builder.as_slice().first(), Some(&event));
        Ok(())
    }

    #[test]
    fn batch_builder_accumulates_multiple_events() -> crate::test_assertions::TestResult {
        let mut builder = BatchBuilder::new();
        let e1 = make_event(RunId::new(1), 0);
        let e2 = make_event(RunId::new(2), 0);
        let e3 = make_event(RunId::new(3), 0);
        builder.push(e1.clone())?;
        builder.push(e2.clone())?;
        builder.push(e3.clone())?;
        check_assert_eq!(builder.len(), 3);
        check_assert_eq!(builder.as_slice(), &[e1, e2, e3]);
        Ok(())
    }

    #[test]
    fn flush_batch_writes_events_readable_from_journal() -> crate::test_assertions::TestResult {
        let (_temp, journal) = temp_journal()?;
        let queue = JournalWriterQueue::new(8, 4, StorageLimits::DEFAULT)?;
        let run = RunId::new(80);
        queue.enqueue_journaled(make_event(run, 0))?;
        queue.enqueue_journaled(make_event(run, 1))?;

        let report = queue.flush_batch(&journal)?;
        check_assert_eq!(report.drained, 2);
        check_assert_eq!(report.written, 2);

        let events = journal.events_for_run(run)?;
        check_assert_eq!(events.len(), 2);
        check_assert_eq!(
            (*events.first().ok_or("events fixture index out of range")?)
                .seq()
                .get(),
            0
        );
        check_assert_eq!(
            (*events.get(1).ok_or("events fixture index out of range")?)
                .seq()
                .get(),
            1
        );
        Ok(())
    }

    #[test]
    fn drain_all_with_mixed_profiles_writes_all() -> crate::test_assertions::TestResult {
        let (_temp, journal) = temp_journal()?;
        let queue = JournalWriterQueue::new(8, 4, StorageLimits::DEFAULT)?;
        let run = RunId::new(90);
        queue.enqueue_journaled(make_event(run, 0))?;
        queue.enqueue_strict(make_event(run, 1))?;
        queue.enqueue_journaled(make_event(run, 2))?;

        let report = queue.drain_all(&journal)?;
        check_assert_eq!(report.drained, 3);
        check_assert_eq!(report.written, 3);

        let events = journal.events_for_run(run)?;
        check_assert_eq!(events.len(), 3);
        Ok(())
    }

    #[test]
    fn flush_batch_persists_strict_events_to_journal() -> crate::test_assertions::TestResult {
        let (_temp, journal) = temp_journal()?;
        let queue = JournalWriterQueue::new(8, 4, StorageLimits::DEFAULT)?;
        let run = RunId::new(100);
        queue.enqueue_strict(make_event(run, 0))?;
        queue.enqueue_strict(make_event(run, 1))?;

        let report = queue.flush_batch(&journal)?;
        check_assert_eq!(report.drained, 2, "strict flush should drain 2 events");
        check_assert_eq!(report.written, 2, "strict flush should write 2 events");

        let events = journal.events_for_run(run)?;
        check_assert_eq!(
            events.len(),
            2,
            "journal should contain 2 strict events after flush"
        );
        check_assert_eq!(
            (*events.first().ok_or("events fixture index out of range")?)
                .seq()
                .get(),
            0,
            "first event seq should be 0"
        );
        check_assert_eq!(
            (*events.get(1).ok_or("events fixture index out of range")?)
                .seq()
                .get(),
            1,
            "second event seq should be 1"
        );
        Ok(())
    }

    #[test]
    fn flush_batch_persists_journaled_events_to_journal() -> crate::test_assertions::TestResult {
        let (_temp, journal) = temp_journal()?;
        let queue = JournalWriterQueue::new(8, 4, StorageLimits::DEFAULT)?;
        let run = RunId::new(101);
        queue.enqueue_journaled(make_event(run, 0))?;
        queue.enqueue_journaled(make_event(run, 1))?;
        queue.enqueue_journaled(make_event(run, 2))?;

        let report = queue.flush_batch(&journal)?;
        check_assert_eq!(report.drained, 3, "journaled flush should drain 3 events");
        check_assert_eq!(report.written, 3, "journaled flush should write 3 events");

        let events = journal.events_for_run(run)?;
        check_assert_eq!(
            events.len(),
            3,
            "journal should contain 3 journaled events after flush"
        );
        Ok(())
    }

    #[test]
    fn flush_batch_mixed_strict_and_journaled_writes_all() -> crate::test_assertions::TestResult {
        let (_temp, journal) = temp_journal()?;
        let queue = JournalWriterQueue::new(8, 4, StorageLimits::DEFAULT)?;
        let run = RunId::new(102);
        queue.enqueue_journaled(make_event(run, 0))?;
        queue.enqueue_strict(make_event(run, 1))?;
        queue.enqueue_journaled(make_event(run, 2))?;
        queue.enqueue_strict(make_event(run, 3))?;

        let report = queue.flush_batch(&journal)?;
        check_assert_eq!(report.drained, 4, "mixed batch should drain 4 events");
        check_assert_eq!(report.written, 4, "mixed batch should write 4 events");

        let events = journal.events_for_run(run)?;
        check_assert_eq!(events.len(), 4, "journal should contain all 4 events");
        check_assert_eq!(
            (*events.first().ok_or("events fixture index out of range")?)
                .seq()
                .get(),
            0
        );
        check_assert_eq!(
            (*events.get(1).ok_or("events fixture index out of range")?)
                .seq()
                .get(),
            1
        );
        check_assert_eq!(
            (*events.get(2).ok_or("events fixture index out of range")?)
                .seq()
                .get(),
            2
        );
        check_assert_eq!(
            (*events.get(3).ok_or("events fixture index out of range")?)
                .seq()
                .get(),
            3
        );
        Ok(())
    }

    #[test]
    fn flush_batch_strict_only_drains_in_batches() -> crate::test_assertions::TestResult {
        let (_temp, journal) = temp_journal()?;
        let queue = JournalWriterQueue::new(8, 2, StorageLimits::DEFAULT)?;
        let run = RunId::new(103);
        queue.enqueue_strict(make_event(run, 0))?;
        queue.enqueue_strict(make_event(run, 1))?;
        queue.enqueue_strict(make_event(run, 2))?;

        let r1 = queue.flush_batch(&journal)?;
        check_assert_eq!(r1.drained, 2);
        check_assert_eq!(r1.written, 2);

        let r2 = queue.flush_batch(&journal)?;
        check_assert_eq!(r2.drained, 1);
        check_assert_eq!(r2.written, 1);

        let events = journal.events_for_run(run)?;
        check_assert_eq!(events.len(), 3, "all strict events should be in journal");
        Ok(())
    }

    #[test]
    fn flush_batch_journaled_only_drains_in_batches() -> crate::test_assertions::TestResult {
        let (_temp, journal) = temp_journal()?;
        let queue = JournalWriterQueue::new(8, 2, StorageLimits::DEFAULT)?;
        let run = RunId::new(104);
        queue.enqueue_journaled(make_event(run, 0))?;
        queue.enqueue_journaled(make_event(run, 1))?;
        queue.enqueue_journaled(make_event(run, 2))?;

        let r1 = queue.flush_batch(&journal)?;
        check_assert_eq!(r1.drained, 2);
        check_assert_eq!(r1.written, 2);

        let r2 = queue.flush_batch(&journal)?;
        check_assert_eq!(r2.drained, 1);
        check_assert_eq!(r2.written, 1);

        let events = journal.events_for_run(run)?;
        check_assert_eq!(events.len(), 3, "all journaled events should be in journal");
        Ok(())
    }

    #[test]
    fn flush_batch_returns_items_in_fifo_order() -> crate::test_assertions::TestResult {
        let (_temp, journal) = temp_journal()?;
        let queue = JournalWriterQueue::new(8, 8, StorageLimits::DEFAULT)?;
        let run = RunId::new(110);
        queue.enqueue_journaled(make_event(run, 0))?;
        queue.enqueue_strict(make_event(run, 1))?;
        queue.enqueue_journaled(make_event(run, 2))?;
        queue.enqueue_strict(make_event(run, 3))?;
        queue.enqueue_journaled(make_event(run, 4))?;

        let report = queue.flush_batch(&journal)?;
        check_assert_eq!(report.drained, 5);

        let events = journal.events_for_run(run)?;
        check_assert_eq!(events.len(), 5, "all 5 events should be present");
        for (i, ev) in events.iter().enumerate() {
            check_assert_eq!(
                ev.seq().get(),
                u64::try_from(i)?,
                "event at index {} should have seq {}, got {}",
                i,
                i,
                ev.seq().get()
            );
        }
        Ok(())
    }

    #[test]
    fn multi_flush_maintains_fifo_across_batches() -> crate::test_assertions::TestResult {
        let (_temp, journal) = temp_journal()?;
        let queue = JournalWriterQueue::new(8, 2, StorageLimits::DEFAULT)?;
        let run = RunId::new(111);
        for i in 0..6u64 {
            if i % 2 == 0 {
                queue
                    .enqueue_strict(make_event(run, i))
                    .map_err(|e| format!("enqueue {i} failed: {e}"))?;
            } else {
                queue
                    .enqueue_journaled(make_event(run, i))
                    .map_err(|e| format!("enqueue {i} failed: {e}"))?;
            }
        }

        for _ in 0..3 {
            let r = queue.flush_batch(&journal)?;
            check_assert_eq!(r.drained, 2, "each flush should drain batch_size events");
        }

        let events = journal.events_for_run(run)?;
        check_assert_eq!(events.len(), 6, "all 6 events should be persisted");
        for (i, ev) in events.iter().enumerate() {
            check_assert_eq!(
                ev.seq().get(),
                u64::try_from(i)?,
                "event at index {} should have seq {}",
                i,
                i
            );
        }
        Ok(())
    }

    #[test]
    fn mixed_batch_with_one_strict_among_journaled_writes_all() -> crate::test_assertions::TestResult
    {
        let (_temp, journal) = temp_journal()?;
        let queue = JournalWriterQueue::new(8, 4, StorageLimits::DEFAULT)?;
        let run = RunId::new(120);
        queue.enqueue_journaled(make_event(run, 0))?;
        queue.enqueue_journaled(make_event(run, 1))?;
        queue.enqueue_strict(make_event(run, 2))?;
        queue.enqueue_journaled(make_event(run, 3))?;

        let report = queue.flush_batch(&journal)?;
        check_assert_eq!(report.drained, 4, "mixed batch should drain all 4");
        check_assert_eq!(report.written, 4, "mixed batch should write all 4");

        let events = journal.events_for_run(run)?;
        check_assert_eq!(events.len(), 4);
        Ok(())
    }

    #[test]
    fn mixed_batch_followed_by_journaled_only_batch() -> crate::test_assertions::TestResult {
        let (_temp, journal) = temp_journal()?;
        let queue = JournalWriterQueue::new(8, 2, StorageLimits::DEFAULT)?;
        let run = RunId::new(121);
        queue.enqueue_strict(make_event(run, 0))?;
        queue.enqueue_journaled(make_event(run, 1))?;
        queue.enqueue_journaled(make_event(run, 2))?;
        queue.enqueue_journaled(make_event(run, 3))?;

        let r1 = queue.flush_batch(&journal)?;
        check_assert_eq!(r1.drained, 2);
        check_assert_eq!(r1.written, 2);

        let r2 = queue.flush_batch(&journal)?;
        check_assert_eq!(r2.drained, 2);
        check_assert_eq!(r2.written, 2);

        let events = journal.events_for_run(run)?;
        check_assert_eq!(
            events.len(),
            4,
            "all events from both batches should be persisted"
        );
        for (i, ev) in events.iter().enumerate() {
            check_assert_eq!(ev.seq().get(), u64::try_from(i)?);
        }
        Ok(())
    }

    #[test]
    fn capacity_limit_applies_to_strict_events() -> crate::test_assertions::TestResult {
        let queue = JournalWriterQueue::new(2, 2, StorageLimits::DEFAULT)?;
        let run = RunId::new(130);
        queue.enqueue_strict(make_event(run, 0))?;
        queue.enqueue_strict(make_event(run, 1))?;
        let result = queue.enqueue_strict(make_event(run, 2));
        check_condition!(
            matches!(result, Err(JournalError::QueueFull)),
            "strict enqueue beyond capacity must yield QueueFull, got {:?}",
            result
        );
        Ok(())
    }

    #[test]
    fn capacity_limit_shared_across_strict_and_journaled() -> crate::test_assertions::TestResult {
        let queue = JournalWriterQueue::new(3, 2, StorageLimits::DEFAULT)?;
        let run = RunId::new(131);
        queue.enqueue_strict(make_event(run, 0))?;
        queue.enqueue_journaled(make_event(run, 1))?;
        queue.enqueue_strict(make_event(run, 2))?;

        let strict_result = queue.enqueue_strict(make_event(run, 3));
        check_condition!(
            matches!(strict_result, Err(JournalError::QueueFull)),
            "strict beyond shared capacity must fail, got {:?}",
            strict_result
        );
        let journaled_result = queue.enqueue_journaled(make_event(run, 4));
        check_condition!(
            matches!(journaled_result, Err(JournalError::QueueFull)),
            "journaled beyond shared capacity must fail, got {:?}",
            journaled_result
        );
        Ok(())
    }

    #[test]
    fn shutdown_drains_mixed_strict_and_journaled() -> crate::test_assertions::TestResult {
        let (_temp, journal) = temp_journal()?;
        let queue = JournalWriterQueue::new(8, 2, StorageLimits::DEFAULT)?;
        let run = RunId::new(140);
        queue.enqueue_strict(make_event(run, 0))?;
        queue.enqueue_journaled(make_event(run, 1))?;
        queue.enqueue_journaled(make_event(run, 2))?;
        queue.enqueue_strict(make_event(run, 3))?;
        queue.enqueue_journaled(make_event(run, 4))?;

        let report = queue.shutdown(&journal)?;
        check_assert_eq!(
            report.drained,
            5,
            "shutdown should drain all 5 mixed events"
        );
        check_assert_eq!(
            report.written,
            5,
            "shutdown should write all 5 mixed events"
        );

        let events = journal.events_for_run(run)?;
        check_assert_eq!(
            events.len(),
            5,
            "journal should have all 5 events after shutdown"
        );
        for (i, ev) in events.iter().enumerate() {
            check_assert_eq!(
                ev.seq().get(),
                u64::try_from(i)?,
                "FIFO order must be preserved"
            );
        }
        Ok(())
    }

    #[test]
    fn shutdown_rejects_strict_and_journaled_after_drain() -> crate::test_assertions::TestResult {
        let (_temp, journal) = temp_journal()?;
        let queue = JournalWriterQueue::new(8, 2, StorageLimits::DEFAULT)?;
        let run = RunId::new(141);
        queue.enqueue_journaled(make_event(run, 0))?;

        queue.shutdown(&journal)?;

        let strict_result = queue.enqueue_strict(make_event(run, 1));
        check_condition!(
            matches!(strict_result, Err(JournalError::QueueShutdown)),
            "strict enqueue after shutdown must fail, got {:?}",
            strict_result
        );
        let journaled_result = queue.enqueue_journaled(make_event(run, 2));
        check_condition!(
            matches!(journaled_result, Err(JournalError::QueueShutdown)),
            "journaled enqueue after shutdown must fail, got {:?}",
            journaled_result
        );
        Ok(())
    }

    #[test]
    fn drain_all_mixed_tiers_across_multiple_batches() -> crate::test_assertions::TestResult {
        let (_temp, journal) = temp_journal()?;
        let queue = JournalWriterQueue::new(16, 3, StorageLimits::DEFAULT)?;
        let run = RunId::new(150);
        for i in 0..7u64 {
            if i % 2 == 0 {
                queue
                    .enqueue_strict(make_event(run, i))
                    .map_err(|e| format!("enqueue {i} failed: {e}"))?;
            } else {
                queue
                    .enqueue_journaled(make_event(run, i))
                    .map_err(|e| format!("enqueue {i} failed: {e}"))?;
            }
        }

        let report = queue.drain_all(&journal)?;
        check_assert_eq!(report.drained, 7, "drain_all should drain all 7 events");
        check_assert_eq!(report.written, 7, "drain_all should write all 7 events");

        let counts = queue.pending_profile_counts()?;
        check_assert_eq!(counts.strict, 0, "queue should be empty after drain_all");
        check_assert_eq!(counts.journaled, 0, "queue should be empty after drain_all");

        let events = journal.events_for_run(run)?;
        check_assert_eq!(events.len(), 7);
        for (i, ev) in events.iter().enumerate() {
            check_assert_eq!(ev.seq().get(), u64::try_from(i)?);
        }
        Ok(())
    }

    #[test]
    fn counts_after_partial_strict_flush() -> crate::test_assertions::TestResult {
        let (_temp, journal) = temp_journal()?;
        let queue = JournalWriterQueue::new(8, 2, StorageLimits::DEFAULT)?;
        let run = RunId::new(160);
        queue.enqueue_strict(make_event(run, 0))?;
        queue.enqueue_journaled(make_event(run, 1))?;
        queue.enqueue_strict(make_event(run, 2))?;
        queue.enqueue_journaled(make_event(run, 3))?;

        let counts_before = queue.pending_profile_counts()?;
        check_assert_eq!(counts_before.strict, 2);
        check_assert_eq!(counts_before.journaled, 2);

        queue.flush_batch(&journal)?;

        let counts_after = queue.pending_profile_counts()?;
        check_assert_eq!(counts_after.strict, 1, "should have 1 strict remaining");
        check_assert_eq!(
            counts_after.journaled,
            1,
            "should have 1 journaled remaining"
        );
        Ok(())
    }

    #[test]
    fn batch_builder_default_trait_yields_empty() {
        let builder = BatchBuilder::default();
        assert!(builder.is_empty(), "default BatchBuilder should be empty");
        assert_eq!(builder.len(), 0, "default BatchBuilder len should be 0");
        assert!(
            builder.as_slice().is_empty(),
            "default BatchBuilder as_slice should be empty"
        );
    }

    #[test]
    fn batch_builder_as_slice_returns_event_order() -> crate::test_assertions::TestResult {
        let mut builder = BatchBuilder::new();
        let e0 = make_event(RunId::new(200), 0);
        let e1 = make_event(RunId::new(201), 0);
        builder.push(e0.clone())?;
        builder.push(e1.clone())?;
        let slice = builder.as_slice();
        check_assert_eq!(slice.len(), 2);
        check_assert_eq!(
            *slice.first().ok_or("slice fixture index out of range")?,
            e0,
            "first element should be e0"
        );
        check_assert_eq!(
            *slice.get(1).ok_or("slice fixture index out of range")?,
            e1,
            "second element should be e1"
        );
        Ok(())
    }

    #[test]
    fn queue_with_capacity_one_accepts_single_event() -> crate::test_assertions::TestResult {
        let queue = JournalWriterQueue::new(1, 1, StorageLimits::DEFAULT)?;
        let run = RunId::new(210);
        queue.enqueue_journaled(make_event(run, 0))?;
        let counts = queue.pending_profile_counts()?;
        check_assert_eq!(counts.journaled, 1);
        Ok(())
    }

    #[test]
    fn queue_with_capacity_one_rejects_second_event() -> crate::test_assertions::TestResult {
        let queue = JournalWriterQueue::new(1, 1, StorageLimits::DEFAULT)?;
        let run = RunId::new(211);
        queue.enqueue_journaled(make_event(run, 0))?;
        let result = queue.enqueue_journaled(make_event(run, 1));
        check_condition!(
            matches!(result, Err(JournalError::QueueFull)),
            "second enqueue on capacity-1 queue must yield QueueFull, got {:?}",
            result
        );
        Ok(())
    }

    #[test]
    fn flush_batch_single_event_with_large_batch_size() -> crate::test_assertions::TestResult {
        let (_temp, journal) = temp_journal()?;
        let queue = JournalWriterQueue::new(10, 10, StorageLimits::DEFAULT)?;
        let run = RunId::new(220);
        queue.enqueue_journaled(make_event(run, 0))?;

        let report = queue.flush_batch(&journal)?;
        check_assert_eq!(report.drained, 1, "should drain the single event");
        check_assert_eq!(report.written, 1, "should write the single event");

        let events = journal.events_for_run(run)?;
        check_assert_eq!(events.len(), 1, "journal should have 1 event");
        Ok(())
    }

    #[test]
    fn drain_all_on_empty_queue_returns_zero() -> crate::test_assertions::TestResult {
        let (_temp, journal) = temp_journal()?;
        let queue = JournalWriterQueue::new(4, 2, StorageLimits::DEFAULT)?;

        let report = queue.drain_all(&journal)?;
        check_assert_eq!(report.drained, 0, "empty drain_all should drain 0");
        check_assert_eq!(report.written, 0, "empty drain_all should write 0");
        Ok(())
    }

    #[test]
    fn flush_then_enqueue_then_flush_again() -> crate::test_assertions::TestResult {
        let (_temp, journal) = temp_journal()?;
        let queue = JournalWriterQueue::new(8, 2, StorageLimits::DEFAULT)?;
        let run = RunId::new(230);

        queue.enqueue_journaled(make_event(run, 0))?;
        queue.enqueue_journaled(make_event(run, 1))?;
        let r1 = queue.flush_batch(&journal)?;
        check_assert_eq!(r1.drained, 2);
        check_assert_eq!(r1.written, 2);

        queue.enqueue_journaled(make_event(run, 2))?;
        queue.enqueue_journaled(make_event(run, 3))?;
        let r2 = queue.flush_batch(&journal)?;
        check_assert_eq!(r2.drained, 2);
        check_assert_eq!(r2.written, 2);

        let events = journal.events_for_run(run)?;
        check_assert_eq!(events.len(), 4, "journal should have all 4 events");
        for (i, ev) in events.iter().enumerate() {
            check_assert_eq!(
                ev.seq().get(),
                u64::try_from(i)?,
                "event at index {} should have seq {}",
                i,
                i
            );
        }
        Ok(())
    }

    #[test]
    fn flush_batch_size_equals_queue_size_drains_all() -> crate::test_assertions::TestResult {
        let (_temp, journal) = temp_journal()?;
        let queue = JournalWriterQueue::new(5, 5, StorageLimits::DEFAULT)?;
        let run = RunId::new(240);
        for i in 0..5u64 {
            queue
                .enqueue_journaled(make_event(run, i))
                .map_err(|e| format!("enqueue {i} failed: {e}"))?;
        }

        let report = queue.flush_batch(&journal)?;
        check_assert_eq!(report.drained, 5, "should drain all 5 events in one flush");
        check_assert_eq!(report.written, 5);

        let counts = queue.pending_profile_counts()?;
        check_assert_eq!(counts.journaled, 0, "queue should be empty after flush");
        Ok(())
    }

    #[test]
    fn pending_profile_counts_reflects_partial_drain() -> crate::test_assertions::TestResult {
        let (_temp, journal) = temp_journal()?;
        let queue = JournalWriterQueue::new(8, 2, StorageLimits::DEFAULT)?;
        let run = RunId::new(250);

        for i in 0..4u64 {
            queue.enqueue_journaled(make_event(run, i))?;
        }
        queue.enqueue_strict(make_event(run, 4))?;
        queue.enqueue_strict(make_event(run, 5))?;

        let counts_before = queue.pending_profile_counts()?;
        check_assert_eq!(counts_before.journaled, 4);
        check_assert_eq!(counts_before.strict, 2);

        queue.flush_batch(&journal)?;

        let counts_after = queue.pending_profile_counts()?;
        check_assert_eq!(
            counts_after.journaled,
            2,
            "should have 2 journaled remaining"
        );
        check_assert_eq!(
            counts_after.strict,
            2,
            "should have 2 strict remaining (not yet flushed)"
        );
        Ok(())
    }

    #[test]
    fn shutdown_on_previously_flushed_queue_still_works() -> crate::test_assertions::TestResult {
        let (_temp, journal) = temp_journal()?;
        let queue = JournalWriterQueue::new(8, 2, StorageLimits::DEFAULT)?;
        let run = RunId::new(260);

        queue.enqueue_journaled(make_event(run, 0))?;
        queue.enqueue_journaled(make_event(run, 1))?;
        queue.flush_batch(&journal)?;

        queue.enqueue_strict(make_event(run, 2))?;
        queue.enqueue_journaled(make_event(run, 3))?;

        let report = queue.shutdown(&journal)?;
        check_assert_eq!(
            report.drained,
            2,
            "shutdown should drain remaining 2 events"
        );
        check_assert_eq!(report.written, 2);

        let events = journal.events_for_run(run)?;
        check_assert_eq!(events.len(), 4);
        Ok(())
    }

    #[test]
    fn queue_holds_exact_capacity_without_overflow() -> crate::test_assertions::TestResult {
        let queue = JournalWriterQueue::new(3, 3, StorageLimits::DEFAULT)?;
        let run = RunId::new(270);

        for i in 0..3u64 {
            queue
                .enqueue_journaled(make_event(run, i))
                .map_err(|e| format!("enqueue {i} failed: {e}"))?;
        }

        let counts = queue.pending_profile_counts()?;
        check_assert_eq!(counts.journaled, 3);

        let result = queue.enqueue_journaled(make_event(run, 3));
        check_condition!(
            matches!(result, Err(JournalError::QueueFull)),
            "enqueue beyond exact capacity must fail, got {:?}",
            result
        );
        Ok(())
    }

    #[test]
    fn flush_batch_rejects_same_batch_duplicate_key() -> crate::test_assertions::TestResult {
        let (_temp, journal) = temp_journal()?;
        let queue = JournalWriterQueue::new(4, 4, StorageLimits::DEFAULT)?;
        let run = RunId::new(280);
        let first = make_event(run, 0);
        let second = JournalEvent::RunAccepted {
            run,
            seq: EventSeq::new(0),
            workflow: WorkflowDigest::from_bytes([0xAB; DIGEST_BYTES]),
        };
        queue.enqueue_journaled(first.clone())?;
        queue.enqueue_journaled(second.clone())?;

        let result = queue.flush_batch(&journal);
        check_condition!(
            matches!(
                &result,
                Err(JournalError::DuplicateStagedKey { run: r, seq: s })
                    if *r == run && *s == EventSeq::new(0)
            ),
            "expected DuplicateStagedKey {{ run, seq=0 }}, got {:?}",
            result
        );

        let events = journal.events_for_run(run)?;
        check_condition!(
            events.is_empty(),
            "journal must contain zero events after a rejected same-batch duplicate, got {}",
            events.len()
        );
        Ok(())
    }

    #[test]
    fn flush_batch_across_calls_handles_idempotent_retry() -> crate::test_assertions::TestResult {
        let (_temp, journal) = temp_journal()?;
        let queue = JournalWriterQueue::new(4, 4, StorageLimits::DEFAULT)?;
        let run = RunId::new(281);
        let event = make_event(run, 0);

        queue.enqueue_journaled(event.clone())?;
        let r1 = queue.flush_batch(&journal)?;
        check_assert_eq!(r1.drained, 1);
        check_assert_eq!(r1.written, 1);

        queue.enqueue_journaled(event.clone())?;
        let r2 = queue.flush_batch(&journal)?;
        check_assert_eq!(r2.drained, 1, "second flush should drain the retried event");
        check_assert_eq!(
            r2.written,
            1,
            "second flush reports the retried event as written (no-op insert)"
        );

        let events = journal.events_for_run(run)?;
        check_assert_eq!(
            events.len(),
            1,
            "journal must contain exactly one event after idempotent retry"
        );
        check_assert_eq!(
            *events.first().ok_or("events fixture index out of range")?,
            event,
            "the durable event must equal the retried payload"
        );
        Ok(())
    }

    #[test]
    fn flush_batch_same_call_drains_already_durable_idempotent_retries()
    -> crate::test_assertions::TestResult {
        let (_temp, journal) = temp_journal()?;
        let queue = JournalWriterQueue::new(4, 4, StorageLimits::DEFAULT)?;
        let run = RunId::new(282);
        let event = make_event(run, 0);

        journal.append_journaled(&event)?;
        queue.enqueue_journaled(event.clone())?;
        queue.enqueue_journaled(event.clone())?;

        let report = queue.flush_batch(&journal)?;
        check_assert_eq!(report.drained, 2, "both queued retries must drain");
        check_assert_eq!(
            report.written,
            2,
            "idempotent no-op retries are counted as processed writes"
        );
        check_condition!(matches!(
            queue.pending_profile_counts(),
            Ok(counts) if counts.journaled == 0 && counts.strict == 0
        ));

        let events = journal.events_for_run(run)?;
        check_assert_eq!(
            events,
            vec![event],
            "durable store must still contain exactly the original event"
        );
        Ok(())
    }

    /// The largest batch is the slot count when the byte budget is larger, and the byte
    /// budget when that is smaller. The byte budget of an empty queue is `capacity` records,
    /// so the two agree for every configuration the server builds.
    #[test]
    fn event_capacity_is_the_smaller_of_slots_and_byte_budget() -> crate::test_assertions::TestResult
    {
        let default_queue = JournalWriterQueue::new(1024, 64, StorageLimits::DEFAULT)?;
        check_assert_eq!(default_queue.event_capacity(), 1024);
        let small_queue = JournalWriterQueue::new(4, 64, StorageLimits::DEFAULT)?;
        check_assert_eq!(small_queue.event_capacity(), 4);
        check_assert_eq!(small_queue.free_event_room()?, 4);
        Ok(())
    }
}
