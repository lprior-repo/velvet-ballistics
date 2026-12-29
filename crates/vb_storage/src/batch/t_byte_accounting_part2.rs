#![forbid(unsafe_code)]
use super::*;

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
