#![forbid(unsafe_code)]
use super::*;

fn frame_bytes(event: &JournalEvent) -> crate::test_assertions::TestResult<u64> {
    let payload = postcard::to_allocvec(event)?;
    let bytes = RECORD_HEADER_BYTES
        .checked_add(payload.len())
        .ok_or("journal frame size overflow")?;
    Ok(u64::try_from(bytes)?)
}

#[test]
fn cumulative_byte_limit_refuses_one_byte_over_then_accepts_same_key_at_limit()
-> crate::test_assertions::TestResult {
    let (_temp, journal) = temp_journal()?;
    let run = RunId::new(105);
    let first = make_event(run, 0);
    let next = JournalEvent::StepStarted {
        run,
        seq: EventSeq::new(1),
        step: StepIdx::ZERO,
        attempt: 1,
    };
    let held = frame_bytes(&first)?;
    let total = held + frame_bytes(&next)?;
    let mut batch = journal.batch();
    batch.byte_limit = Some(total - 1);
    batch.append_event(&first)?;
    let rejected = batch.append_event(&next);
    check_condition!(
        matches!(rejected,
        Err(JournalError::JournalBatchBytesExceeded { attempted, limit })
            if attempted == total && limit == total - 1),
        "unexpected result: {rejected:?}"
    );
    check_assert_eq!(
        (batch.len(), batch.staged_event_bytes(), batch.is_aborted()),
        (1, held, false)
    );
    batch.byte_limit = Some(total);
    batch.append_event(&next)?;
    check_assert_eq!(batch.staged_event_bytes(), total);
    batch.commit()?;
    check_assert_eq!(journal.events_for_run(run)?, vec![first, next]);
    Ok(())
}

#[test]
fn terminal_byte_overflow_preserves_checkpoint_and_staged_prefix()
-> crate::test_assertions::TestResult {
    let (_temp, journal) = temp_journal()?;
    for (id, limit) in [(106, Some(u64::MAX)), (107, None)] {
        let run = RunId::new(id);
        let first = make_event(run, 0);
        let terminal = JournalEvent::RunKilled {
            run,
            seq: EventSeq::new(1),
            attempt: 1,
        };
        journal.put_checkpoint(run, EventSeq::ZERO, b"open")?;
        let mut batch = journal.batch();
        batch.append_event(&first)?;
        batch.byte_limit = limit;
        // Seed only the unreachable counter. The encoded row crosses MAX by one.
        let held = u64::MAX - frame_bytes(&terminal)? + 1;
        batch.staged_bytes = held;
        let result = batch.append_event(&terminal);
        check_condition!(
            matches!(
                (limit, &result),
                (
                    Some(_),
                    Err(JournalError::JournalBatchBytesExceeded {
                        attempted: u64::MAX,
                        limit: u64::MAX
                    })
                ) | (None, Err(JournalError::SequenceOverflow))
            ),
            "limit {limit:?}: {result:?}"
        );
        check_assert_eq!(
            (batch.len(), batch.staged_event_bytes(), batch.is_aborted()),
            (1, held, false)
        );
        batch.commit()?;
        check_assert_eq!(journal.events_for_run(run)?, vec![first]);
        check_assert_eq!(
            journal.checkpoints(run)?,
            vec![(EventSeq::ZERO, b"open".to_vec())]
        );
    }
    Ok(())
}

#[test]
fn rejected_duplicate_event_not_staged_in_batch() -> crate::test_assertions::TestResult {
    let (_temp, journal) = temp_journal()?;
    let run = RunId::new(100);
    let event = make_event(run, 0);

    let mut batch1 = JournalWriteBatch::new(&journal);
    batch1.append_event(&event)?;
    batch1.commit()?;

    let mut batch2 = JournalWriteBatch::new(&journal);
    let initial_len = batch2.len();
    let result = batch2.append_event(&event);
    check_condition!(
        matches!(result, Err(JournalError::DuplicateEvent { .. })),
        "must be DuplicateEvent, got {result:?}"
    );
    check_assert_eq!(
        batch2.len(),
        initial_len,
        "batch len must be unchanged after duplicate rejection"
    );
    Ok(())
}

#[test]
fn batch_len_unchanged_after_queue_full() -> crate::test_assertions::TestResult {
    let (_temp, journal) = temp_journal()?;
    let run = RunId::new(101);
    let mut batch = JournalWriteBatch::new(&journal);

    for i in 0..MAX_BATCH_COUNT {
        batch.append_event(&make_event(run, u64::try_from(i)?))?;
    }
    check_assert_eq!(batch.len(), MAX_BATCH_COUNT);

    let result = batch.append_event(&make_event(run, u64::try_from(MAX_BATCH_COUNT)?));
    check_condition!(
        matches!(result, Err(JournalError::QueueFull)),
        "must be QueueFull, got {result:?}"
    );
    check_assert_eq!(
        batch.len(),
        MAX_BATCH_COUNT,
        "len must be unchanged after QueueFull rejection"
    );
    Ok(())
}

#[test]
fn batch_remains_open_after_queue_full() -> crate::test_assertions::TestResult {
    let (_temp, journal) = temp_journal()?;
    let run = RunId::new(102);
    let mut batch = JournalWriteBatch::new(&journal);

    for i in 0..3 {
        batch.append_event(&make_event(run, i))?;
    }
    check_assert_eq!(batch.len(), 3);

    for i in 3..MAX_BATCH_COUNT {
        batch.append_event(&make_event(run, u64::try_from(i)?))?;
    }

    let result = batch.append_event(&make_event(run, u64::try_from(MAX_BATCH_COUNT)?));
    check_condition!(
        matches!(result, Err(JournalError::QueueFull)),
        "must be QueueFull"
    );

    check_assert_eq!(
        batch.len(),
        MAX_BATCH_COUNT,
        "QueueFull must not abort the batch"
    );
    Ok(())
}

#[test]
fn rejected_event_not_persisted_after_commit() -> crate::test_assertions::TestResult {
    let (_temp, journal) = temp_journal()?;
    let run = RunId::new(103);
    let mut batch = JournalWriteBatch::new(&journal);

    for i in 0..3 {
        batch.append_event(&make_event(run, i))?;
    }
    for i in 3..MAX_BATCH_COUNT {
        batch.append_event(&make_event(run, u64::try_from(i)?))?;
    }
    let result = batch.append_event(&make_event(run, u64::try_from(MAX_BATCH_COUNT)?));
    check_condition!(
        matches!(result, Err(JournalError::QueueFull)),
        "overflow must be QueueFull"
    );

    batch.commit()?;

    let events = journal.events_for_run(run)?;
    check_assert_eq!(
        events.len(),
        MAX_BATCH_COUNT,
        "only MAX_BATCH_COUNT events must be persisted, not rejected ones"
    );
    Ok(())
}

#[test]
fn rejected_event_key_usable_in_subsequent_batch() -> crate::test_assertions::TestResult {
    let (_temp, journal) = temp_journal()?;
    let run = RunId::new(104);
    let mut batch1 = JournalWriteBatch::new(&journal);

    for i in 0..MAX_BATCH_COUNT {
        batch1.append_event(&make_event(run, u64::try_from(i)?))?;
    }
    let result = batch1.append_event(&make_event(run, u64::try_from(MAX_BATCH_COUNT)?));
    check_condition!(
        matches!(result, Err(JournalError::QueueFull)),
        "overflow must be QueueFull"
    );
    batch1.commit()?;

    let mut batch2 = JournalWriteBatch::new(&journal);
    let result = batch2.append_event(&make_event(run, u64::try_from(MAX_BATCH_COUNT)?));
    check_condition!(
        result.is_ok(),
        "rejected key must be reusable in subsequent batch, got {result:?}"
    );
    Ok(())
}
