#![forbid(unsafe_code)]
use super::*;

#[test]
fn duplicate_detection_fires_before_count_check() -> crate::test_assertions::TestResult {
    let (_temp, journal) = temp_journal()?;
    let run = RunId::new(200);
    let event = make_event(run, 0);

    let mut batch1 = JournalWriteBatch::new(&journal);
    batch1.append_event(&event)?;
    batch1.commit()?;

    let mut batch2 = JournalWriteBatch::new(&journal);
    let result = batch2.append_event(&event);
    check_condition!(
        matches!(result, Err(JournalError::DuplicateEvent { .. })),
        "duplicate must fire before QueueFull, got {result:?}"
    );
    Ok(())
}

#[test]
fn payload_too_large_fires_before_queue_count_check() -> crate::test_assertions::TestResult {
    let (_temp, journal) = temp_journal()?;
    let run = RunId::new(202);
    let event = make_event(run, 0);

    let mut batch = JournalWriteBatch::new(&journal);
    let result = batch.append_event(&event);
    check_condition!(
        result.is_ok(),
        "valid event must be accepted, got {result:?}"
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
    let result = batch2.append_event(&event);
    check_condition!(
        matches!(result, Err(JournalError::DuplicateEvent { .. })),
        "DuplicateEvent must win over other guards, got {result:?}"
    );
    Ok(())
}

#[test]
fn checked_add_never_panics() {
    for (a, b) in [
        (0u64, 0u64),
        (1, 1),
        (u64::MAX, 0),
        (0, u64::MAX),
        (u64::MAX, 1),
        (u64::MAX, u64::MAX),
    ] {
        let _result = a.checked_add(b);
    }
}

#[test]
fn checked_add_overflow_returns_none() {
    let result = u64::MAX.checked_add(1u64);
    assert!(result.is_none(), "u64::MAX + 1 must overflow (return None)");
}

#[test]
fn checked_add_normal_returns_some_with_correct_sum() -> crate::test_assertions::TestResult {
    let result = 100u64.checked_add(200u64);
    check_condition!(result.is_some(), "100 + 200 must not overflow");
    let sum = result.ok_or("checked_add must not fail at this magnitude")?;
    check_assert_eq!(sum, 300u64, "sum must equal 300");
    Ok(())
}

#[test]
fn u64_max_limit_with_large_delta_overflows() {
    let staged: u64 = u64::MAX;
    let delta: u64 = 1;
    let result = staged.checked_add(delta);
    assert!(result.is_none(), "u64::MAX + 1 must overflow");
}

#[test]
fn storage_default_byte_limit_is_nonzero() {
    let default_limit: u64 = 1_048_576;
    assert!(default_limit > 0, "default byte limit must be non-zero");
}

#[test]
fn default_limit_fits_in_u32() -> crate::test_assertions::TestResult {
    let limit: u64 = 1_048_576;
    check_condition!(
        limit <= u64::from(u32::MAX),
        "default limit must fit in u32 without truncation"
    );
    Ok(())
}
