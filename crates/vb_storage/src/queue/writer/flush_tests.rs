use super::*;
use crate::EventSeq;
use crate::test_checks::require;
use vb_core::{RunId, StepIdx, WorkflowDigest};

type TestResult = Result<(), Box<dyn std::error::Error>>;

fn event(seq: u64) -> JournalEvent {
    JournalEvent::RunAccepted {
        run: RunId::new(900),
        seq: EventSeq::new(seq),
        workflow: WorkflowDigest::from_bytes([9; 32]),
    }
}

fn event_for_run(run: u64, seq: u64) -> JournalEvent {
    JournalEvent::RunAccepted {
        run: RunId::new(run),
        seq: EventSeq::new(seq),
        workflow: WorkflowDigest::from_bytes([9; 32]),
    }
}

#[test]
fn pending_high_water_tracks_per_run_queued_prefix() -> TestResult {
    fn check_prefixes(
        run_900: Option<EventSeq>,
        run_901: Option<EventSeq>,
        run_902: Option<EventSeq>,
    ) {
        assert_eq!(run_900, Some(EventSeq::new(1)));
        assert_eq!(run_901, Some(EventSeq::new(0)));
        assert_eq!(run_902, None);
    }
    let queue = JournalWriterQueue::new(8, 4, StorageLimits::DEFAULT)?;
    queue.enqueue_journaled(event_for_run(900, 0))?;
    queue.enqueue_journaled(event_for_run(901, 0))?;
    queue.enqueue_journaled(event_for_run(900, 1))?;
    check_prefixes(
        queue.pending_high_water_for_run(RunId::new(900))?,
        queue.pending_high_water_for_run(RunId::new(901))?,
        queue.pending_high_water_for_run(RunId::new(902))?,
    );
    Ok(())
}

#[test]
fn durable_service_respects_batch_limit_and_fifo() -> TestResult {
    fn check_first_batch(
        report: JournalWriterFlushReport,
        rows: &[JournalEvent],
        journaled: usize,
    ) {
        assert_eq!(report.written, 2);
        assert_eq!(report.drained, 2);
        assert_eq!(rows, [event(0), event(1)]);
        assert_eq!(journaled, 1);
    }
    fn check_last_batch(report: JournalWriterFlushReport, rows: &[JournalEvent]) {
        assert_eq!(report.written, 1);
        assert_eq!(report.drained, 1);
        assert_eq!(rows, [event(0), event(1), event(2)]);
    }
    let dir = tempfile::tempdir()?;
    let journal = FjallJournal::open(dir.path(), None)?;
    let queue = JournalWriterQueue::new(8, 2, StorageLimits::DEFAULT)?;
    for seq in 0..3 {
        queue.enqueue_journaled(event(seq))?;
    }
    let first = queue.flush_batch_durable(&journal)?;
    check_first_batch(
        first,
        &journal.events_for_run(RunId::new(900))?,
        queue.pending_profile_counts()?.journaled,
    );
    let last = queue.flush_batch_durable(&journal)?;
    check_last_batch(last, &journal.events_for_run(RunId::new(900))?);
    Ok(())
}

#[test]
fn commit_failure_preserves_entire_batch_and_retry_commits_once() -> TestResult {
    fn check_retained(journaled: usize) {
        assert_eq!(journaled, 2);
    }
    fn check_retry(report: JournalWriterFlushReport, journaled: usize, rows: &[JournalEvent]) {
        assert_eq!(report.written, 2);
        assert_eq!(report.drained, 2);
        assert_eq!(journaled, 0);
        assert_eq!(rows, [event(0), event(1)]);
    }
    let dir = tempfile::tempdir()?;
    let journal = FjallJournal::open(dir.path(), None)?;
    let queue = JournalWriterQueue::new(8, 2, StorageLimits::DEFAULT)?;
    queue.enqueue_journaled(event(0))?;
    queue.enqueue_journaled(event(1))?;
    journal.fail_next_batch_commit_for_test();
    let result = queue.flush_batch_durable(&journal);
    require(
        matches!(result, Err(JournalError::Fjall(fjall::Error::Io(error))) if error.kind() == std::io::ErrorKind::Other),
        "expected Fjall with matching error details",
    )?;
    check_retained(queue.pending_profile_counts()?.journaled);
    require(
        journal.events_for_run(RunId::new(900))?.is_empty(),
        "failed flush left visible rows",
    )?;
    let retry = queue.flush_batch_durable(&journal)?;
    check_retry(
        retry,
        queue.pending_profile_counts()?.journaled,
        &journal.events_for_run(RunId::new(900))?,
    );
    Ok(())
}

#[test]
fn idempotent_visible_event_requires_barrier_before_durable_drain() -> TestResult {
    fn check_barrier_failure(journaled: usize, rows: &[JournalEvent]) {
        assert_eq!(journaled, 1);
        assert_eq!(rows, [event(0)]);
    }
    fn check_retry(report: JournalWriterFlushReport, journaled: usize, rows: &[JournalEvent]) {
        assert_eq!(report.written, 1);
        assert_eq!(report.drained, 1);
        assert_eq!(journaled, 0);
        assert_eq!(rows, [event(0)]);
    }
    let dir = tempfile::tempdir()?;
    let journal = FjallJournal::open(dir.path(), None)?;
    let queue = JournalWriterQueue::new(8, 2, StorageLimits::DEFAULT)?;
    journal.append_journaled(&event(0))?;
    queue.enqueue_journaled(event(0))?;
    journal.fail_next_persist_for_test();
    require(
        matches!(
            queue.flush_batch_durable(&journal),
            Err(JournalError::StrictDurabilityFailed)
        ),
        "expected StrictDurabilityFailed with matching error details",
    )?;
    check_barrier_failure(
        queue.pending_profile_counts()?.journaled,
        &journal.events_for_run(RunId::new(900))?,
    );
    let retry = queue.flush_batch_durable(&journal)?;
    check_retry(
        retry,
        queue.pending_profile_counts()?.journaled,
        &journal.events_for_run(RunId::new(900))?,
    );
    Ok(())
}

#[test]
fn shutdown_commit_failure_retains_batch_closes_admission_and_retries() -> TestResult {
    fn check_retained(journaled: usize) {
        assert_eq!(journaled, 3);
    }
    fn check_retry(report: JournalWriterFlushReport, rows: &[JournalEvent], journaled: usize) {
        assert_eq!(report.written, 3);
        assert_eq!(report.drained, 3);
        assert_eq!(rows, [event(0), event(1), event(2)]);
        assert_eq!(journaled, 0);
    }
    fn check_repeated_shutdown(report: JournalWriterFlushReport) {
        assert_eq!(report.written, 0);
        assert_eq!(report.drained, 0);
    }
    let dir = tempfile::tempdir()?;
    let journal = FjallJournal::open(dir.path(), None)?;
    let queue = JournalWriterQueue::new(3, 2, StorageLimits::DEFAULT)?;
    for seq in 0..3 {
        queue.enqueue_journaled(event(seq))?;
    }
    journal.fail_next_batch_commit_for_test();
    require(
        matches!(
            queue.shutdown_durable(&journal),
            Err(JournalError::Fjall(_))
        ),
        "expected Fjall with matching error details",
    )?;
    check_retained(queue.pending_profile_counts()?.journaled);
    require(
        journal.events_for_run(RunId::new(900))?.is_empty(),
        "failed flush left visible rows",
    )?;
    require(
        matches!(
            queue.enqueue_journaled(event(3)),
            Err(JournalError::QueueShutdown)
        ),
        "expected QueueShutdown with matching error details",
    )?;
    let retry = queue.shutdown_durable(&journal)?;
    check_retry(
        retry,
        &journal.events_for_run(RunId::new(900))?,
        queue.pending_profile_counts()?.journaled,
    );
    check_repeated_shutdown(queue.shutdown_durable(&journal)?);
    Ok(())
}

#[test]
fn shutdown_idempotent_barrier_failure_retains_ownership_for_retry() -> TestResult {
    fn check_barrier_failure(journaled: usize, rows: &[JournalEvent]) {
        assert_eq!(journaled, 2);
        assert_eq!(rows, [event(0)]);
    }
    fn check_retry(report: JournalWriterFlushReport, rows: &[JournalEvent], journaled: usize) {
        assert_eq!(report.written, 2);
        assert_eq!(report.drained, 2);
        assert_eq!(rows, [event(0), event(1)]);
        assert_eq!(journaled, 0);
    }
    let dir = tempfile::tempdir()?;
    let journal = FjallJournal::open(dir.path(), None)?;
    let queue = JournalWriterQueue::new(2, 1, StorageLimits::DEFAULT)?;
    journal.append_journaled(&event(0))?;
    queue.enqueue_journaled(event(0))?;
    queue.enqueue_journaled(event(1))?;
    journal.fail_next_persist_for_test();
    require(
        matches!(
            queue.shutdown_durable(&journal),
            Err(JournalError::StrictDurabilityFailed)
        ),
        "expected StrictDurabilityFailed with matching error details",
    )?;
    check_barrier_failure(
        queue.pending_profile_counts()?.journaled,
        &journal.events_for_run(RunId::new(900))?,
    );
    let retry = queue.shutdown_durable(&journal)?;
    check_retry(
        retry,
        &journal.events_for_run(RunId::new(900))?,
        queue.pending_profile_counts()?.journaled,
    );
    Ok(())
}

fn checkpoint(seq: u64, payload_len: usize) -> JournalEvent {
    JournalEvent::RetryCheckpoint {
        run: RunId::new(900),
        seq: EventSeq::new(seq),
        attempt: 1,
        step: StepIdx::new(0),
        payload_digest: [0; 32],
        payload: vec![0u8; payload_len],
    }
}

fn max_payload_bytes() -> Result<usize, Box<dyn std::error::Error>> {
    Ok(usize::try_from(
        crate::constants::MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
    )?)
}

fn check_rejection(counts: JournalWriterQueueProfileCounts) {
    assert_eq!(counts.journaled, 0);
    assert_eq!(counts.strict, 0);
}

fn check_drain(report: JournalWriterFlushReport) {
    assert_eq!(report.written, 1);
    assert_eq!(report.drained, 1);
}

#[test]
fn oversized_payload_rejected_at_enqueue_leaves_queue_draining() -> TestResult {
    let dir = tempfile::tempdir()?;
    let journal = FjallJournal::open(dir.path(), None)?;
    let queue = JournalWriterQueue::new(8, 2, StorageLimits::DEFAULT)?;
    let max = max_payload_bytes()?;
    let oversized = checkpoint(0, max.checked_add(1).ok_or("payload overflow")?);
    let size = u32::try_from(postcard::experimental::serialized_size(&oversized)?)?;
    require(
        matches!(
            queue.enqueue_journaled(oversized),
            Err(JournalError::PayloadTooLarge { len, max: limit })
                if len == size && limit == crate::constants::MAX_JOURNAL_EVENT_PAYLOAD_BYTES
        ),
        "expected PayloadTooLarge with matching error details",
    )?;
    check_rejection(queue.pending_profile_counts()?);
    queue.enqueue_journaled(event(1))?;
    let report = queue.flush_batch_durable(&journal)?;
    check_drain(report);
    Ok(())
}

#[test]
fn payload_gate_matches_flush_boundary_exactly() -> TestResult {
    fn check_encoded_size(encoded: usize, expected: usize) {
        assert_eq!(encoded, expected);
    }
    let dir = tempfile::tempdir()?;
    let journal = FjallJournal::open(dir.path(), None)?;
    let queue = JournalWriterQueue::new(8, 2, StorageLimits::DEFAULT)?;
    let max = max_payload_bytes()?;
    let empty_size = postcard::experimental::serialized_size(&checkpoint(0, 0))?;
    let exact_fit = max
        .checked_sub(empty_size)
        .and_then(|remaining| remaining.checked_sub(2))
        .ok_or("payload cannot fit record metadata")?;
    let fitting = checkpoint(1, exact_fit);
    check_encoded_size(postcard::experimental::serialized_size(&fitting)?, max);
    queue.enqueue_journaled(fitting)?;
    let report = queue.flush_batch_durable(&journal)?;
    check_drain(report);

    let one_over = checkpoint(2, exact_fit.checked_add(1).ok_or("payload overflow")?);
    check_encoded_size(
        postcard::experimental::serialized_size(&one_over)?,
        max.checked_add(1).ok_or("payload overflow")?,
    );
    require(
        matches!(
            queue.enqueue_journaled(one_over),
            Err(JournalError::PayloadTooLarge { .. })
        ),
        "expected PayloadTooLarge with matching error details",
    )?;
    Ok(())
}

#[test]
fn oversized_batch_member_rejects_whole_batch_without_partial_push() -> TestResult {
    let queue = JournalWriterQueue::new(8, 4, StorageLimits::DEFAULT)?;
    let max = max_payload_bytes()?;
    let result = queue.enqueue_journaled_batch(vec![
        event(0),
        checkpoint(1, max.checked_add(1).ok_or("payload overflow")?),
        event(2),
    ]);
    require(
        matches!(result, Err(JournalError::PayloadTooLarge { .. })),
        "expected PayloadTooLarge with matching error details",
    )?;
    check_rejection(queue.pending_profile_counts()?);
    Ok(())
}

#[test]
fn payload_check_runs_before_capacity_check() -> TestResult {
    let queue = JournalWriterQueue::new(2, 2, StorageLimits::DEFAULT)?;
    queue.enqueue_journaled(event(0))?;
    queue.enqueue_journaled(event(1))?;
    require(
        matches!(
            queue.enqueue_journaled(event(2)),
            Err(JournalError::QueueFull)
        ),
        "expected QueueFull with matching error details",
    )?;
    let max = max_payload_bytes()?;
    require(
        matches!(
            queue.enqueue_journaled(checkpoint(3, max.checked_add(1).ok_or("payload overflow")?)),
            Err(JournalError::PayloadTooLarge { .. })
        ),
        "expected PayloadTooLarge with matching error details",
    )?;
    Ok(())
}

#[test]
fn shutdown_check_runs_before_payload_check() -> TestResult {
    let dir = tempfile::tempdir()?;
    let journal = FjallJournal::open(dir.path(), None)?;
    let queue = JournalWriterQueue::new(8, 2, StorageLimits::DEFAULT)?;
    queue.shutdown(&journal)?;
    let max = max_payload_bytes()?;
    require(
        matches!(
            queue.enqueue_journaled(checkpoint(0, max.checked_add(1).ok_or("payload overflow")?)),
            Err(JournalError::QueueShutdown)
        ),
        "expected QueueShutdown with matching error details",
    )?;
    Ok(())
}
