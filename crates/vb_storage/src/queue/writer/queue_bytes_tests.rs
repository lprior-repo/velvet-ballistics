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
        payload: vec![0u8; payload_len],
    }
}

fn encoded_record_bytes(event: &JournalEvent) -> Result<u64, Box<dyn std::error::Error>> {
    let payload = postcard::experimental::serialized_size(event)?;
    let record = u64::try_from(payload)?
        .checked_add(u64::from(crate::constants::RECORD_HEADER_LEN))
        .ok_or_else(|| std::io::Error::other("record size overflow"))?;
    Ok(record)
}

fn pending_bytes(queue: &JournalWriterQueue) -> Result<u64, Box<dyn std::error::Error>> {
    let state = queue
        .state
        .lock()
        .map_err(|_| std::io::Error::other("queue lock poisoned"))?;
    Ok(state.pending_bytes)
}

fn check_rejection(counts: JournalWriterQueueProfileCounts, bytes: u64) {
    assert_eq!(counts.journaled, 0);
    assert_eq!(counts.strict, 0);
    assert_eq!(bytes, 0);
}

#[test]
fn configured_payload_limit_rejects_before_queue_mutation() -> TestResult {
    fn check_first_flush(report: JournalWriterFlushReport, bytes: u64) {
        assert_eq!(report.written, 1);
        assert_eq!(report.drained, 1);
        assert_eq!(bytes, 0);
    }
    fn check_second_flush(
        report: JournalWriterFlushReport,
        bytes: u64,
        rows: &[JournalEvent],
        expected: &[JournalEvent],
    ) {
        assert_eq!(report.written, 1);
        assert_eq!(report.drained, 1);
        assert_eq!(bytes, 0);
        assert_eq!(rows, expected);
    }
    let accepted = checkpoint(0, 64);
    let measured = postcard::experimental::serialized_size(&accepted)?;
    let configured = u32::try_from(measured.checked_sub(1).ok_or("empty payload size")?)?;
    let limits = StorageLimits {
        max_journal_event_payload_bytes: configured,
    };
    let queue = JournalWriterQueue::new(4, 2, limits)?;

    let result = queue.enqueue_journaled(accepted);

    require(
        matches!(
            result,
            Err(JournalError::PayloadTooLarge { len, max })
                if usize::try_from(len).ok() == Some(measured) && max == configured
        ),
        "expected PayloadTooLarge with matching error details",
    )?;
    check_rejection(queue.pending_profile_counts()?, pending_bytes(&queue)?);

    let dir = tempfile::tempdir()?;
    let journal = FjallJournal::open(dir.path(), None)?;
    let healthy = checkpoint(0, 0);
    queue.enqueue_journaled(healthy.clone())?;
    let first_report = queue.flush_batch_durable(&journal)?;
    check_first_flush(first_report, pending_bytes(&queue)?);

    let after_flush = checkpoint(1, 0);
    queue.enqueue_journaled(after_flush.clone())?;
    let second_report = queue.flush_batch_durable(&journal)?;
    check_second_flush(
        second_report,
        pending_bytes(&queue)?,
        &journal.events_for_run(RunId::new(900))?,
        &[healthy, after_flush],
    );
    Ok(())
}

#[test]
fn configured_payload_limit_accepts_exact_serialized_boundary() -> TestResult {
    fn check_boundary(
        report: JournalWriterFlushReport,
        rows: &[JournalEvent],
        expected: &[JournalEvent],
    ) {
        assert_eq!(report.written, 1);
        assert_eq!(report.drained, 1);
        assert_eq!(rows, expected);
    }
    let accepted = checkpoint(0, 64);
    let configured = u32::try_from(postcard::experimental::serialized_size(&accepted)?)?;
    let limits = StorageLimits {
        max_journal_event_payload_bytes: configured,
    };
    let queue = JournalWriterQueue::new(4, 2, limits)?;
    let dir = tempfile::tempdir()?;
    let journal = FjallJournal::open(dir.path(), None)?;

    queue.enqueue_journaled(accepted.clone())?;
    let report = queue.flush_batch_durable(&journal)?;

    check_boundary(
        report,
        &journal.events_for_run(RunId::new(900))?,
        &[accepted],
    );
    Ok(())
}

#[test]
fn zero_payload_limit_rejects_nonempty_event() -> TestResult {
    let rejected = checkpoint(0, 0);
    let measured = postcard::experimental::serialized_size(&rejected)?;
    let limits = StorageLimits {
        max_journal_event_payload_bytes: 0,
    };
    let queue = JournalWriterQueue::new(1, 1, limits)?;

    let result = queue.enqueue_journaled(rejected);

    require(
        matches!(
            result,
            Err(JournalError::PayloadTooLarge { len, max })
                if usize::try_from(len).ok() == Some(measured) && max == 0
        ),
        "expected PayloadTooLarge with matching error details",
    )?;
    check_rejection(queue.pending_profile_counts()?, pending_bytes(&queue)?);
    Ok(())
}

#[test]
fn configured_payload_limit_above_global_cap_keeps_global_ceiling() -> TestResult {
    let global_max = crate::constants::MAX_JOURNAL_EVENT_PAYLOAD_BYTES;
    let payload_len = usize::try_from(global_max)?
        .checked_add(1)
        .ok_or("size overflow")?;
    let rejected = checkpoint(0, payload_len);
    let measured = postcard::experimental::serialized_size(&rejected)?;
    let limits = StorageLimits {
        max_journal_event_payload_bytes: u32::MAX,
    };
    let queue = JournalWriterQueue::new(1, 1, limits)?;

    let result = queue.enqueue_journaled(rejected);

    require(
        matches!(
            result,
            Err(JournalError::PayloadTooLarge { len, max })
                if usize::try_from(len).ok() == Some(measured) && max == global_max
        ),
        "expected PayloadTooLarge with matching error details",
    )?;
    check_rejection(queue.pending_profile_counts()?, pending_bytes(&queue)?);
    Ok(())
}

#[test]
fn late_oversized_batch_member_precedes_capacity_error_without_mutation() -> TestResult {
    fn check_reservation(bytes: u64, expected_bytes: u64) {
        assert_eq!(bytes, expected_bytes);
    }
    fn check_retained(
        journaled: usize,
        bytes: u64,
        expected_bytes: u64,
        run_900: Option<EventSeq>,
    ) {
        assert_eq!(journaled, 1);
        assert_eq!(bytes, expected_bytes);
        assert_eq!(run_900, Some(EventSeq::new(0)));
    }
    fn check_flush(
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
    let queued = checkpoint(0, 64);
    let first = checkpoint(2, 64);
    let oversized = checkpoint(3, 65);
    let configured = u32::try_from(postcard::experimental::serialized_size(&first)?)?;
    let limits = StorageLimits {
        max_journal_event_payload_bytes: configured,
    };
    let queue = JournalWriterQueue::new(1, 1, limits)?;
    queue.enqueue_journaled(queued.clone())?;
    let reserved_bytes = encoded_record_bytes(&queued)?;
    check_reservation(pending_bytes(&queue)?, reserved_bytes);
    let measured = postcard::experimental::serialized_size(&oversized)?;

    let result = queue.enqueue_journaled_batch(vec![first, oversized]);

    require(
        matches!(
            result,
            Err(JournalError::PayloadTooLarge { len, max })
                if usize::try_from(len).ok() == Some(measured) && max == configured
        ),
        "expected PayloadTooLarge with matching error details",
    )?;
    check_retained(
        queue.pending_profile_counts()?.journaled,
        pending_bytes(&queue)?,
        reserved_bytes,
        queue.pending_high_water_for_run(RunId::new(900))?,
    );

    let dir = tempfile::tempdir()?;
    let journal = FjallJournal::open(dir.path(), None)?;
    let report = queue.flush_batch_durable(&journal)?;
    check_flush(
        report,
        queue.pending_profile_counts()?.journaled,
        pending_bytes(&queue)?,
        &journal.events_for_run(RunId::new(900))?,
        &[queued],
    );
    Ok(())
}

#[test]
fn valid_batch_over_capacity_returns_queue_full_without_reservation() -> TestResult {
    let queue = JournalWriterQueue::new(2, 1, StorageLimits::DEFAULT)?;

    let result = queue.enqueue_journaled_batch(vec![
        checkpoint(0, 64),
        checkpoint(1, 64),
        checkpoint(2, 64),
    ]);

    require(
        matches!(result, Err(JournalError::QueueFull)),
        "expected QueueFull with matching error details",
    )?;
    check_rejection(queue.pending_profile_counts()?, pending_bytes(&queue)?);
    Ok(())
}

fn check_pair_reserved(counts: JournalWriterQueueProfileCounts, bytes: u64, expected_bytes: u64) {
    assert_eq!(counts.journaled, 2);
    assert_eq!(counts.strict, 0);
    assert_eq!(bytes, expected_bytes);
}

#[test]
fn queue_byte_reservation_is_retained_on_failure_and_released_after_commit() -> TestResult {
    fn check_retry(
        report: JournalWriterFlushReport,
        bytes: u64,
        journaled: usize,
        rows: &[JournalEvent],
        expected: &[JournalEvent],
    ) {
        assert_eq!(report.written, 2);
        assert_eq!(report.drained, 2);
        assert_eq!(bytes, 0);
        assert_eq!(journaled, 0);
        assert_eq!(rows, expected);
    }
    let first = checkpoint(0, 600_000);
    let second = checkpoint(1, 600_000);
    let queue = JournalWriterQueue::new(4, 4, StorageLimits::DEFAULT)?;
    let dir = tempfile::tempdir()?;
    let journal = FjallJournal::open(dir.path(), None)?;
    let expected_bytes = encoded_record_bytes(&first)?
        .checked_add(encoded_record_bytes(&second)?)
        .ok_or_else(|| std::io::Error::other("queue size overflow"))?;
    queue.enqueue_journaled(first.clone())?;
    queue.enqueue_journaled(second.clone())?;
    check_pair_reserved(
        queue.pending_profile_counts()?,
        pending_bytes(&queue)?,
        expected_bytes,
    );
    journal.fail_next_batch_commit_for_test();
    require(
        matches!(
            queue.flush_batch_durable(&journal),
            Err(JournalError::Fjall(_))
        ),
        "expected Fjall with matching error details",
    )?;
    check_pair_reserved(
        queue.pending_profile_counts()?,
        pending_bytes(&queue)?,
        expected_bytes,
    );
    check_retry(
        queue.flush_batch_durable(&journal)?,
        pending_bytes(&queue)?,
        queue.pending_profile_counts()?.journaled,
        &journal.events_for_run(RunId::new(900))?,
        &[first, second],
    );
    Ok(())
}

#[test]
fn atomic_batch_larger_than_flush_count_is_committed_whole() -> TestResult {
    fn check_flush(
        report: JournalWriterFlushReport,
        journaled: usize,
        bytes: u64,
        rows: &[JournalEvent],
        expected: &[JournalEvent],
    ) {
        assert_eq!(report.written, 2);
        assert_eq!(report.drained, 2);
        assert_eq!(journaled, 0);
        assert_eq!(bytes, 0);
        assert_eq!(rows, expected);
    }
    let queue = JournalWriterQueue::new(4, 1, StorageLimits::DEFAULT)?;
    let first = checkpoint(0, 64);
    let second = checkpoint(1, 64);
    let dir = tempfile::tempdir()?;
    let journal = FjallJournal::open(dir.path(), None)?;

    queue.enqueue_journaled_batch(vec![first.clone(), second.clone()])?;
    let expected_bytes = encoded_record_bytes(&first)?
        .checked_add(encoded_record_bytes(&second)?)
        .ok_or_else(|| std::io::Error::other("batch size overflow"))?;
    check_pair_reserved(
        queue.pending_profile_counts()?,
        pending_bytes(&queue)?,
        expected_bytes,
    );
    let report = queue.flush_batch_durable(&journal)?;

    check_flush(
        report,
        queue.pending_profile_counts()?.journaled,
        pending_bytes(&queue)?,
        &journal.events_for_run(RunId::new(900))?,
        &[first, second],
    );
    Ok(())
}

// Selection is checked against fixed boundaries, independently of select_group.
// Different payload sizes expose retirement of the wrong records even when
// the number of retired records happens to match.
#[test]
fn grouped_flush_dst_preserves_prefix_and_exact_byte_reservations() -> TestResult {
    let schedules: [(usize, &[usize]); 4] = [
        (1, &[1, 2, 1, 1, 3, 1]),
        (2, &[1, 2, 2, 3, 1]),
        (3, &[3, 2, 3, 1]),
        (4, &[4, 4, 1]),
    ];
    for (limit, drains) in schedules {
        let dir = tempfile::tempdir()?;
        let journal = FjallJournal::open(dir.path(), None)?;
        let queue = JournalWriterQueue::new(9, limit, StorageLimits::DEFAULT)?;
        let groups = [
            vec![checkpoint(0, 4)],
            vec![checkpoint(1, 7), checkpoint(2, 11)],
            vec![checkpoint(3, 31)],
            vec![checkpoint(4, 63)],
            vec![checkpoint(5, 127), checkpoint(6, 128), checkpoint(7, 129)],
            vec![checkpoint(8, 257)],
        ];
        let mut events = Vec::with_capacity(9);
        for group in groups {
            events.extend_from_slice(&group);
            if let [single] = group.as_slice() {
                queue.enqueue_journaled(single.clone())?;
            } else {
                queue.enqueue_journaled_batch(group)?;
            }
            check_reservations(&queue, &events, limit)?;
        }
        let mut retired = 0_usize;
        for &expected in drains {
            let report = queue.flush_batch_durable(&journal)?;
            if (report.written, report.drained) != (expected, expected) {
                return Err(format!(
                    "limit={limit} retired={retired} expected={expected} got={report:?}"
                )
                .into());
            }
            retired = retired.checked_add(expected).ok_or("retirement overflow")?;
            let (prefix, remaining) = events.split_at_checked(retired).ok_or("invalid prefix")?;
            check_reservations(&queue, remaining, limit)?;
            if journal.events_for_run_full(RunId::new(900))? != prefix {
                return Err(
                    format!("wrong committed prefix at limit={limit} retired={retired}").into(),
                );
            }
        }
        if retired != events.len() {
            return Err(format!("incomplete schedule at limit={limit}").into());
        }
    }
    Ok(())
}

fn check_reservations(
    queue: &JournalWriterQueue,
    remaining: &[JournalEvent],
    limit: usize,
) -> TestResult {
    let mut expected = 0_u64;
    for event in remaining {
        let payload_len = u64::try_from(postcard::to_allocvec(event)?.len())?;
        expected = expected
            .checked_add(u64::from(crate::constants::RECORD_HEADER_LEN))
            .and_then(|n| n.checked_add(payload_len))
            .ok_or("expected byte count overflow")?;
    }
    let actual = pending_bytes(queue)?;
    let count = queue.pending_profile_counts()?.journaled;
    if actual != expected || count != remaining.len() {
        return Err(format!("limit={limit} expected {} records/{expected} bytes, got {count} records/{actual} bytes", remaining.len()).into());
    }
    Ok(())
}
