use super::*;
use crate::EventSeq;
use crate::test_checks::require;
use vb_core::{RunId, StepIdx};

type TestResult = Result<(), Box<dyn std::error::Error>>;

fn checkpoint(seq: u64, payload_len: usize) -> JournalEvent {
    JournalEvent::RetryCheckpoint {
        run: RunId::new(900),
        seq: EventSeq::new(seq),
        attempt: 1,
        step: StepIdx::new(0),
        payload_digest: [0; 32],
        payload: vec![0; payload_len],
    }
}

fn record_bytes(event: &JournalEvent) -> Result<u64, Box<dyn std::error::Error>> {
    let payload = postcard::experimental::serialized_size(event)?;
    let header = u64::from(crate::constants::RECORD_HEADER_LEN);
    Ok(u64::try_from(payload)?
        .checked_add(header)
        .ok_or("record size overflow")?)
}

fn pending_bytes(queue: &JournalWriterQueue) -> Result<u64, Box<dyn std::error::Error>> {
    let state = queue
        .state
        .lock()
        .map_err(|_| std::io::Error::other("queue lock poisoned"))?;
    Ok(state.pending_bytes)
}

#[test]
fn partial_flush_releases_exact_atomic_batch_bytes() -> TestResult {
    fn check_reservation(bytes: u64, expected_bytes: u64) {
        assert_eq!(bytes, expected_bytes);
    }
    fn check_group(
        report: JournalWriterFlushReport,
        bytes: u64,
        expected_bytes: u64,
        journaled: usize,
        rows: &[JournalEvent],
        expected: &[JournalEvent],
    ) {
        assert_eq!(report.written, 2);
        assert_eq!(report.drained, 2);
        assert_eq!(bytes, expected_bytes);
        assert_eq!(journaled, 1);
        assert_eq!(rows, expected);
    }
    fn check_trailing(
        report: JournalWriterFlushReport,
        bytes: u64,
        journaled: usize,
        rows: &[JournalEvent],
        expected: &[JournalEvent],
    ) {
        assert_eq!(report.written, 1);
        assert_eq!(report.drained, 1);
        assert_eq!(bytes, 0);
        assert_eq!(journaled, 0);
        assert_eq!(rows, expected);
    }
    let first = checkpoint(0, 16);
    let second = checkpoint(1, 24);
    let trailing = checkpoint(2, 8);
    let batch_bytes = record_bytes(&first)?
        .checked_add(record_bytes(&second)?)
        .ok_or("batch size overflow")?;
    let all_bytes = batch_bytes
        .checked_add(record_bytes(&trailing)?)
        .ok_or("queue size overflow")?;
    let queue = JournalWriterQueue::new(4, 1, StorageLimits::DEFAULT)?;
    let dir = tempfile::tempdir()?;
    let journal = FjallJournal::open(dir.path(), None)?;

    queue.enqueue_journaled_batch(vec![first.clone(), second.clone()])?;
    queue.enqueue_journaled(trailing.clone())?;
    check_reservation(pending_bytes(&queue)?, all_bytes);

    let batch_report = queue.flush_batch_durable(&journal)?;
    check_group(
        batch_report,
        pending_bytes(&queue)?,
        record_bytes(&trailing)?,
        queue.pending_profile_counts()?.journaled,
        &journal.events_for_run(RunId::new(900))?,
        &[first, second],
    );

    let trailing_report = queue.flush_batch_durable(&journal)?;
    check_trailing(
        trailing_report,
        pending_bytes(&queue)?,
        queue.pending_profile_counts()?.journaled,
        &journal.events_for_run(RunId::new(900))?,
        &[checkpoint(0, 16), checkpoint(1, 24), trailing],
    );
    Ok(())
}

#[test]
fn staging_failure_preserves_reservation_until_repaired_retry() -> TestResult {
    fn check_retained(
        journaled: usize,
        bytes: u64,
        expected_bytes: u64,
        record: &[u8],
        expected: &[u8],
    ) {
        assert_eq!(journaled, 1);
        assert_eq!(bytes, expected_bytes);
        assert_eq!(record, expected);
    }
    fn check_retry(
        report: JournalWriterFlushReport,
        journaled: usize,
        bytes: u64,
        rows: &[JournalEvent],
        expected: &[JournalEvent],
    ) {
        assert_eq!(report.written, 1);
        assert_eq!(report.drained, 1);
        assert_eq!(journaled, 0);
        assert_eq!(bytes, 0);
        assert_eq!(rows, expected);
    }
    let queued = checkpoint(0, 16);
    let queue = JournalWriterQueue::new(2, 2, StorageLimits::DEFAULT)?;
    let dir = tempfile::tempdir()?;
    let journal = FjallJournal::open(dir.path(), None)?;
    let key = crate::keys::run_event_key(queued.run_id(), queued.seq())?;
    let corrupt = crate::codec::encode_record(
        crate::constants::MAGIC_JOURNAL_EVENT,
        queued.record_kind(),
        queued.seq().get(),
        &(),
        crate::constants::MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
    )?;
    journal.events.insert(key.to_vec(), corrupt.clone())?;
    queue.enqueue_journaled(queued.clone())?;
    let expected_bytes = record_bytes(&queued)?;

    require(
        matches!(
            queue.flush_batch_durable(&journal),
            Err(JournalError::PostcardDecodeFailed(
                postcard::Error::DeserializeUnexpectedEnd
            ))
        ),
        "expected PostcardDecodeFailed with matching error details",
    )?;
    check_retained(
        queue.pending_profile_counts()?.journaled,
        pending_bytes(&queue)?,
        expected_bytes,
        journal
            .events
            .get(key.as_slice())?
            .ok_or("injected record missing")?
            .as_ref(),
        corrupt.as_slice(),
    );

    journal.events.remove(key.as_slice())?;
    let report = queue.flush_batch_durable(&journal)?;
    check_retry(
        report,
        queue.pending_profile_counts()?.journaled,
        pending_bytes(&queue)?,
        &journal.events_for_run(RunId::new(900))?,
        &[queued],
    );
    Ok(())
}

#[test]
fn shutdown_precedes_payload_validation_for_batch_enqueue() -> TestResult {
    fn check_shutdown(report: JournalWriterFlushReport) {
        assert_eq!(report.written, 0);
        assert_eq!(report.drained, 0);
    }
    fn check_rejection(journaled: usize, bytes: u64) {
        assert_eq!(journaled, 0);
        assert_eq!(bytes, 0);
    }
    let limits = StorageLimits {
        max_journal_event_payload_bytes: 1,
    };
    let queue = JournalWriterQueue::new(2, 1, limits)?;
    let dir = tempfile::tempdir()?;
    let journal = FjallJournal::open(dir.path(), None)?;
    check_shutdown(queue.shutdown_durable(&journal)?);

    let result = queue.enqueue_journaled_batch(vec![checkpoint(0, 64)]);
    require(
        matches!(result, Err(JournalError::QueueShutdown)),
        "expected QueueShutdown with matching error details",
    )?;
    check_rejection(
        queue.pending_profile_counts()?.journaled,
        pending_bytes(&queue)?,
    );
    Ok(())
}

#[test]
fn invalid_run_id_rejected_at_enqueue_without_poisoning_queue() -> TestResult {
    fn check_rejection(journaled: usize, strict: usize, bytes: u64) {
        assert_eq!(journaled, 0);
        assert_eq!(strict, 0);
        assert_eq!(bytes, 0);
    }
    fn check_retry(
        report: JournalWriterFlushReport,
        rows: &[JournalEvent],
        expected: &[JournalEvent],
    ) {
        assert_eq!(report.written, 1);
        assert_eq!(report.drained, 1);
        assert_eq!(rows, expected);
    }
    let dir = tempfile::tempdir()?;
    let journal = FjallJournal::open(dir.path(), None)?;
    let queue = JournalWriterQueue::new(4, 2, StorageLimits::DEFAULT)?;
    let invalid = JournalEvent::RetryCheckpoint {
        run: RunId::new(0),
        seq: EventSeq::new(0),
        attempt: 1,
        step: StepIdx::new(0),
        payload_digest: [0; 32],
        payload: Vec::new(),
    };

    require(
        matches!(
            queue.enqueue_journaled(invalid.clone()),
            Err(JournalError::InvalidRunId { run }) if run == RunId::new(0)
        ),
        "expected InvalidRunId with matching error details",
    )?;
    require(
        matches!(
            queue.enqueue_strict(invalid.clone()),
            Err(JournalError::InvalidRunId { run }) if run == RunId::new(0)
        ),
        "expected InvalidRunId with matching error details",
    )?;
    require(
        matches!(
            queue.enqueue_journaled_batch(vec![checkpoint(0, 8), invalid]),
            Err(JournalError::InvalidRunId { run }) if run == RunId::new(0)
        ),
        "expected InvalidRunId with matching error details",
    )?;
    check_rejection(
        queue.pending_profile_counts()?.journaled,
        queue.pending_profile_counts()?.strict,
        pending_bytes(&queue)?,
    );

    let healthy = checkpoint(0, 8);
    queue.enqueue_journaled(healthy.clone())?;
    let report = queue.flush_batch_durable(&journal)?;
    check_retry(
        report,
        &journal.events_for_run(RunId::new(900))?,
        &[healthy],
    );
    Ok(())
}

#[test]
fn invalid_attempt_refuses_the_whole_group_before_reserving_queue_space() -> TestResult {
    let dir = tempfile::tempdir()?;
    let journal = FjallJournal::open(dir.path(), None)?;
    let queue = JournalWriterQueue::new(3, 3, StorageLimits::DEFAULT)?;
    let run = RunId::new(900);
    let first = checkpoint(0, 8);
    let invalid = JournalEvent::ActionFailedEvent {
        run,
        seq: EventSeq::new(1),
        step: StepIdx::ZERO,
        action: vb_core::ActionId::new(1),
        attempt: 0,
    };
    queue.enqueue_strict(first.clone())?;
    for rejected in [
        queue.enqueue_strict(invalid.clone()),
        queue.enqueue_journaled(invalid.clone()),
        queue.enqueue_journaled_batch(vec![checkpoint(1, 8), invalid]),
    ] {
        check_condition!(matches!(rejected, Err(JournalError::InvalidEvent)));
    }
    let counts = queue.pending_profile_counts()?;
    check_assert_eq!((counts.strict, counts.journaled), (1, 0));
    check_assert_eq!(pending_bytes(&queue)?, record_bytes(&first)?);
    check_assert_eq!(queue.pending_high_water_for_run(run)?, Some(EventSeq::ZERO));
    let second = checkpoint(1, 8);
    queue.enqueue_journaled(second.clone())?;
    let flushed = queue.flush_batch_durable(&journal)?;
    check_assert_eq!((flushed.written, flushed.drained), (2, 2));
    drop(journal);
    let reopened = FjallJournal::open(dir.path(), None)?;
    check_assert_eq!(reopened.events_for_run_full(run)?, vec![first, second]);
    Ok(())
}

#[test]
fn reserved_seq_max_rejected_at_flush_with_sequence_overflow() -> TestResult {
    fn check_retained(journaled: usize) {
        assert_eq!(journaled, 1);
    }
    let dir = tempfile::tempdir()?;
    let journal = FjallJournal::open(dir.path(), None)?;
    let queue = JournalWriterQueue::new(4, 2, StorageLimits::DEFAULT)?;
    // Simulate a corrupt pending entry to keep testing the independent flush guard.
    queue.enqueue_journaled(checkpoint(u64::MAX - 1, 8))?;
    {
        let mut state = queue.state.lock().map_err(|_| "queue lock poisoned")?;
        let row = state.pending.front_mut().ok_or("expected pending row")?;
        row.event = checkpoint(u64::MAX, 8);
    }
    require(
        matches!(
            queue.flush_batch_durable(&journal),
            Err(JournalError::SequenceOverflow)
        ),
        "expected SequenceOverflow with matching error details",
    )?;
    check_retained(queue.pending_profile_counts()?.journaled);
    require(
        journal.events_for_run(RunId::new(900))?.is_empty(),
        "failed flush left visible rows",
    )?;
    Ok(())
}

#[test]
fn probe_accepting_writes_rejects_when_pending_bytes_at_limit() -> TestResult {
    let queue = JournalWriterQueue::new(2, 1, StorageLimits::DEFAULT)?;
    require(
        queue.probe_accepting_writes().is_ok(),
        "empty queue refused admission",
    )?;

    {
        let mut state = queue
            .state
            .lock()
            .map_err(|_| std::io::Error::other("queue lock poisoned"))?;
        state.pending_bytes = queue.max_pending_bytes;
    }

    require(
        matches!(queue.probe_accepting_writes(), Err(JournalError::QueueFull)),
        "expected QueueFull with matching error details",
    )?;
    Ok(())
}

fn poison_journal_writer(lock: &std::sync::Mutex<()>) {
    struct InterruptedWriter;
    let outcome = std::thread::scope(|scope| {
        scope
            .spawn(|| {
                if let Ok(_guard) = lock.lock() {
                    std::panic::resume_unwind(Box::new(InterruptedWriter));
                }
            })
            .join()
    });
    assert!(matches!(outcome, Err(payload) if payload.is::<InterruptedWriter>()));
    assert!(lock.is_poisoned());
}

#[test]
fn poisoned_writer_stops_both_flush_modes_before_staging_or_retirement() -> TestResult {
    let queued = checkpoint(0, 16);
    let bytes = record_bytes(&queued)?;
    let run = queued.run_id();
    // A conflicting row would produce DuplicateEvent if preparation ran
    // before taking the journal lock. A vacant key would permit a write.
    for occupied in [false, true] {
        let dir = tempfile::tempdir()?;
        let journal = FjallJournal::open(dir.path(), None)?;
        let queue = JournalWriterQueue::new(1, 1, StorageLimits::DEFAULT)?;
        queue.enqueue_journaled(queued.clone())?;
        let mut expected = Vec::new();
        if occupied {
            let competing = checkpoint(0, 24);
            journal.append_strict(&competing)?;
            expected.push(competing);
        }
        poison_journal_writer(&journal.write_lock);
        for flush in [
            JournalWriterQueue::flush_batch,
            JournalWriterQueue::flush_batch_durable,
        ] {
            match flush(&queue, &journal) {
                Err(JournalError::WriteLockPoisoned) => {}
                other => return Err(format!("expected poisoned writer, got {other:?}").into()),
            }
            check_assert_eq!(journal.events_for_run(run)?, expected);
            check_assert_eq!(
                queue.pending_profile_counts()?,
                JournalWriterQueueProfileCounts {
                    journaled: 1,
                    strict: 0
                }
            );
            check_assert_eq!(pending_bytes(&queue)?, bytes);
        }

        // The interrupted writer acquired the lock but never changed the store.
        journal.write_lock.clear_poison();
        if occupied {
            match queue.flush_batch_durable(&journal) {
                Err(JournalError::DuplicateEvent { run: id, seq }) => {
                    check_assert_eq!((id, seq), (run, queued.seq()));
                }
                other => return Err(format!("expected conflicting event, got {other:?}").into()),
            }
        } else {
            check_assert_eq!(
                queue.flush_batch_durable(&journal)?,
                JournalWriterFlushReport {
                    drained: 1,
                    written: 1
                }
            );
            check_assert_eq!(pending_bytes(&queue)?, 0);
            expected.push(queued.clone());
        }
        check_assert_eq!(journal.events_for_run(run)?, expected);
    }
    Ok(())
}

#[test]
fn reserved_sequence_rejected_before_reservation() -> TestResult {
    let queue = JournalWriterQueue::new(4, 2, StorageLimits::DEFAULT)?;
    let first = checkpoint(0, 8);
    queue.enqueue_journaled(first.clone())?;
    for rejection in [
        queue.enqueue_strict(checkpoint(u64::MAX, 8)),
        queue.enqueue_journaled(checkpoint(u64::MAX, 8)),
        queue.enqueue_journaled_batch(vec![checkpoint(1, 8), checkpoint(u64::MAX, 8)]),
    ] {
        check_condition!(
            matches!(rejection, Err(JournalError::SequenceOverflow)),
            "{rejection:?}"
        );
    }
    check_assert_eq!(queue.pending_events()?, vec![first.clone()]);
    check_assert_eq!(pending_bytes(&queue)?, record_bytes(&first)?);
    queue.enqueue_strict(checkpoint(u64::MAX - 1, 8))?;
    Ok(())
}

#[test]
fn journaled_failure_retains_reservation_until_retry_and_reopen() -> TestResult {
    let dir = tempfile::tempdir()?;
    let journal = FjallJournal::open(dir.path(), None)?;
    let queue = JournalWriterQueue::new(2, 2, StorageLimits::DEFAULT)?;
    let rows = vec![checkpoint(0, 8), checkpoint(1, 8)];
    queue.enqueue_journaled_batch(rows.clone())?;
    let reserved = pending_bytes(&queue)?;
    journal.fail_next_batch_commit_for_test();
    check_condition!(matches!(
        queue.flush_batch(&journal),
        Err(JournalError::Fjall(fjall::Error::Io(_)))
    ));
    check_assert_eq!(queue.pending_events()?, rows);
    check_assert_eq!(pending_bytes(&queue)?, reserved);
    check_condition!(journal.events_for_run_full(RunId::new(900))?.is_empty());
    let report = queue.flush_batch(&journal)?;
    check_assert_eq!(
        (report.drained, report.written, pending_bytes(&queue)?),
        (2, 2, 0)
    );
    journal.persist_strict()?;
    drop(journal);
    let reopened = FjallJournal::open(dir.path(), None)?;
    check_assert_eq!(reopened.events_for_run_full(RunId::new(900))?, rows);
    Ok(())
}

impl JournalWriterQueue {
    pub(crate) fn corrupt_pending_admission_seq(&self) -> TestResult {
        let mut state = self.state.lock().map_err(|_| "queue lock poisoned")?;
        let row = state.pending.front_mut().ok_or("expected pending row")?;
        let JournalEvent::RunAdmissionBudget { seq, .. } = &mut row.event else {
            return Err("expected pending admission".into());
        };
        check_assert_eq!(*seq, EventSeq::new(u64::MAX - 1));
        *seq = EventSeq::new(u64::MAX);
        Ok(())
    }
}
