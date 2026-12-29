#![forbid(unsafe_code)]
use super::*;

#[test]
fn duplicate_detection_fires_before_byte_check() -> crate::test_assertions::TestResult {
    let (_temp, journal) = temp_journal()?;
    let run = RunId::new(200);
    let event = make_event(run, 0);

    let mut batch1 = JournalWriteBatch::new(&journal);
    batch1.append_event(&event)?;
    batch1.commit()?;

    let mut batch2 = JournalWriteBatch::new(&journal);
    batch2.byte_limit = Some(0);
    let result = batch2.append_event(&event);
    check_condition!(
        matches!(result, Err(JournalError::DuplicateEvent { .. })),
        "duplicate must fire before byte refusal, got {result:?}"
    );
    Ok(())
}

#[test]
fn payload_too_large_fires_before_batch_byte_check() -> crate::test_assertions::TestResult {
    let (_temp, journal) = temp_journal()?;
    let run = RunId::new(202);
    let oversized = vec![0u8; usize::try_from(MAX_JOURNAL_EVENT_PAYLOAD_BYTES)?];
    let event = JournalEvent::SlotWrittenEvent {
        run,
        seq: EventSeq::new(0),
        slot: SlotIdx::new(0),
        value: Some(oversized),
        extra: None,
        attempt: 1,
    };

    let mut batch = JournalWriteBatch::new(&journal);
    batch.byte_limit = Some(0);
    let result = batch.append_event(&event);
    check_condition!(
        matches!(result, Err(JournalError::PayloadTooLarge { .. })),
        "oversized event must be rejected with PayloadTooLarge, got {result:?}"
    );
    check_assert_eq!(batch.len(), 0, "rejected event must not be staged");
    check_assert_eq!(batch.staged_event_bytes(), 0);
    check_condition!(!batch.is_aborted());
    let retry = batch.append_event(&make_event(run, 0));
    check_condition!(
        matches!(
            retry,
            Err(JournalError::JournalBatchBytesExceeded { limit: 0, .. })
        ),
        "small event should reach the byte guard: {retry:?}"
    );
    Ok(())
}

#[test]
fn queue_full_fires_before_any_possible_encoding_guard_for_new_events()
-> crate::test_assertions::TestResult {
    let (_temp, journal) = temp_journal()?;
    let run = RunId::new(201);
    let mut batch = JournalWriteBatch::new(&journal);

    for i in 0..MAX_BATCH_COUNT {
        batch.append_event(&make_event(run, u64::try_from(i)?))?;
    }
    let result = batch.append_event(&make_event(run, u64::try_from(MAX_BATCH_COUNT)?));
    check_condition!(
        matches!(result, Err(JournalError::QueueFull)),
        "QueueFull must fire at count limit, got {result:?}"
    );
    let held = batch.staged_event_bytes();
    let oversized = JournalEvent::SlotWrittenEvent {
        run,
        seq: EventSeq::new(u64::try_from(MAX_BATCH_COUNT)?),
        slot: SlotIdx::new(0),
        value: Some(vec![0; usize::try_from(MAX_JOURNAL_EVENT_PAYLOAD_BYTES)?]),
        extra: None,
        attempt: 1,
    };
    let result = batch.append_event(&oversized);
    check_condition!(
        matches!(result, Err(JournalError::QueueFull)),
        "count must precede payload validation: {result:?}"
    );
    check_assert_eq!(
        (batch.len(), batch.staged_event_bytes()),
        (MAX_BATCH_COUNT, held)
    );
    Ok(())
}

#[test]
fn duplicate_and_queue_full_conflict_duplicate_wins() -> crate::test_assertions::TestResult {
    let (_temp, journal) = temp_journal()?;
    let run = RunId::new(204);
    let event = make_event(run, 0);

    let mut batch1 = JournalWriteBatch::new(&journal);
    batch1.append_event(&event)?;
    batch1.commit()?;

    let mut batch2 = JournalWriteBatch::new(&journal);
    for i in 0..MAX_BATCH_COUNT {
        batch2.append_event(&make_event(RunId::new(205), u64::try_from(i)?))?;
    }
    check_assert_eq!(batch2.len(), MAX_BATCH_COUNT);
    let result = batch2.append_event(&event);
    check_condition!(
        matches!(result, Err(JournalError::DuplicateEvent { .. })),
        "DuplicateEvent must win over other guards, got {result:?}"
    );
    check_condition!(batch2.is_aborted());
    check_condition!(matches!(batch2.commit(), Err(JournalError::BatchAborted)));
    check_condition!(journal.events_for_run(RunId::new(205))?.is_empty());
    Ok(())
}
