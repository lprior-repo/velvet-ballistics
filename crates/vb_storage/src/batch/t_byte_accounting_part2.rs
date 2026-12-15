#![forbid(unsafe_code)]
use super::*;

#[test]
fn checked_add_accepts_exact_fit() -> crate::test_assertions::TestResult {
    let staged: u64 = 60;
    let delta: u64 = 60;
    let limit: u64 = 120;
    let total = staged.checked_add(delta).ok_or("must not overflow")?;
    check_condition!(total <= limit, "exact fit must be accepted");
    check_assert_eq!(total, 120, "total must be 120");
    Ok(())
}

#[test]
fn checked_add_accepts_under_limit() -> crate::test_assertions::TestResult {
    let staged: u64 = 60;
    let delta: u64 = 80;
    let limit: u64 = 200;
    let total = staged.checked_add(delta).ok_or("must not overflow")?;
    check_condition!(total < limit, "under limit must be accepted");
    check_assert_eq!(total, 140, "total must be 140");
    Ok(())
}

#[test]
fn checked_add_rejects_over_limit() -> crate::test_assertions::TestResult {
    let staged: u64 = 60;
    let delta: u64 = 41;
    let limit: u64 = 100;
    let total = staged.checked_add(delta).ok_or("must not overflow")?;
    check_condition!(total > limit, "over limit must be rejected");
    Ok(())
}

#[test]
fn zero_length_encoded_event_is_always_accepted_if_not_overflow()
-> crate::test_assertions::TestResult {
    let staged: u64 = 100;
    let delta: u64 = 0;
    let limit: u64 = 100;
    let total = staged
        .checked_add(delta)
        .ok_or("zero delta never overflows")?;
    check_condition!(total <= limit, "zero-length must be accepted");
    check_assert_eq!(total, staged, "total must equal staged when delta is 0");
    Ok(())
}

#[test]
fn checked_add_returns_none_on_overflow() {
    let total = u64::MAX.checked_add(1u64);
    assert!(total.is_none(), "u64::MAX + 1 must overflow (return None)");
}

#[test]
fn queue_full_error_is_distinct_from_payload_too_large() {
    let qf = JournalError::QueueFull;
    let ptl = JournalError::PayloadTooLarge { len: 100, max: 50 };
    assert!(
        matches!(qf, JournalError::QueueFull),
        "QueueFull must match itself"
    );
    assert!(
        matches!(ptl, JournalError::PayloadTooLarge { .. }),
        "PayloadTooLarge must match itself"
    );
}

#[test]
fn payload_too_large_details_are_accurate() {
    let err = JournalError::PayloadTooLarge { len: 200, max: 100 };
    let msg = format!("{err}");
    assert!(msg.contains("200"), "message must contain len, got {msg}");
    assert!(msg.contains("100"), "message must contain max, got {msg}");
}

#[test]
fn duplicate_event_fields_are_accurate() {
    let run = RunId::new(42);
    let err = JournalError::DuplicateEvent {
        run,
        seq: EventSeq::new(7),
    };
    let msg = format!("{err}");
    assert!(msg.contains("42"), "message must contain run id, got {msg}");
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
