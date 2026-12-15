use super::*;
use crate::EventSeq;
use crate::test_checks::{compare, require};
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
    compare(pending_bytes(&queue)?, all_bytes)?;

    let batch_report = queue.flush_batch_durable(&journal)?;
    compare((batch_report.written, batch_report.drained), (2, 2))?;
    compare(pending_bytes(&queue)?, record_bytes(&trailing)?)?;
    compare(queue.pending_profile_counts()?.journaled, 1)?;
    compare(
        journal.events_for_run(RunId::new(900))?,
        vec![first, second],
    )?;

    let trailing_report = queue.flush_batch_durable(&journal)?;
    compare((trailing_report.written, trailing_report.drained), (1, 1))?;
    compare(pending_bytes(&queue)?, 0)?;
    compare(queue.pending_profile_counts()?.journaled, 0)?;
    compare(
        journal.events_for_run(RunId::new(900))?,
        vec![checkpoint(0, 16), checkpoint(1, 24), trailing],
    )?;
    Ok(())
}

#[test]
fn staging_failure_preserves_reservation_until_repaired_retry() -> TestResult {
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
    compare(queue.pending_profile_counts()?.journaled, 1)?;
    compare(pending_bytes(&queue)?, expected_bytes)?;
    compare(
        journal
            .events
            .get(key.as_slice())?
            .ok_or("injected record missing")?
            .as_ref(),
        corrupt.as_slice(),
    )?;

    journal.events.remove(key.as_slice())?;
    let report = queue.flush_batch_durable(&journal)?;
    compare((report.written, report.drained), (1, 1))?;
    compare(queue.pending_profile_counts()?.journaled, 0)?;
    compare(pending_bytes(&queue)?, 0)?;
    compare(journal.events_for_run(RunId::new(900))?, vec![queued])?;
    Ok(())
}

#[test]
fn shutdown_precedes_payload_validation_for_batch_enqueue() -> TestResult {
    let limits = StorageLimits {
        max_journal_event_payload_bytes: 1,
    };
    let queue = JournalWriterQueue::new(2, 1, limits)?;
    let dir = tempfile::tempdir()?;
    let journal = FjallJournal::open(dir.path(), None)?;
    compare(queue.shutdown_durable(&journal)?.drained, 0)?;

    let result = queue.enqueue_journaled_batch(vec![checkpoint(0, 64)]);
    require(
        matches!(result, Err(JournalError::QueueShutdown)),
        "expected QueueShutdown with matching error details",
    )?;
    compare(queue.pending_profile_counts()?.journaled, 0)?;
    compare(pending_bytes(&queue)?, 0)?;
    Ok(())
}

#[test]
fn invalid_run_id_rejected_at_enqueue_without_poisoning_queue() -> TestResult {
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
    compare(queue.pending_profile_counts()?.journaled, 0)?;
    compare(queue.pending_profile_counts()?.strict, 0)?;
    compare(pending_bytes(&queue)?, 0)?;

    let healthy = checkpoint(0, 8);
    queue.enqueue_journaled(healthy.clone())?;
    let report = queue.flush_batch_durable(&journal)?;
    compare((report.written, report.drained), (1, 1))?;
    compare(journal.events_for_run(RunId::new(900))?, vec![healthy])?;
    Ok(())
}

#[test]
fn reserved_seq_max_rejected_at_flush_with_sequence_overflow() -> TestResult {
    let dir = tempfile::tempdir()?;
    let journal = FjallJournal::open(dir.path(), None)?;
    let queue = JournalWriterQueue::new(4, 2, StorageLimits::DEFAULT)?;
    queue.enqueue_journaled(checkpoint(u64::MAX, 8))?;
    require(
        matches!(
            queue.flush_batch_durable(&journal),
            Err(JournalError::SequenceOverflow)
        ),
        "expected SequenceOverflow with matching error details",
    )?;
    compare(queue.pending_profile_counts()?.journaled, 1)?;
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
