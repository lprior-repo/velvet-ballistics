#![forbid(unsafe_code)]
use super::*;

#[test]
fn batch_strict_mode_commits_successfully() -> crate::test_assertions::TestResult {
    let (_temp, journal) = temp_journal()?;
    let run = RunId::new(500);
    let event = make_event(run, 0);

    let batch = JournalWriteBatch::new(&journal);
    let mut batch = batch.strict();
    batch.append_event(&event)?;
    batch.commit()?;

    let events = journal.events_for_run(run)?;
    check_assert_eq!(events.len(), 1);
    Ok(())
}

#[test]
fn empty_strict_batch_commit_succeeds() -> crate::test_assertions::TestResult {
    let (_temp, journal) = temp_journal()?;
    let batch = JournalWriteBatch::new(&journal);
    let batch = batch.strict();
    check_condition!(batch.is_empty());
    check_assert_eq!(batch.len(), 0);
    batch.commit()?;
    Ok(())
}

#[test]
fn strict_batch_all_events_durable_after_commit() -> crate::test_assertions::TestResult {
    let (_temp, journal) = temp_journal()?;
    let run = RunId::new(1001);

    let batch = JournalWriteBatch::new(&journal);
    let mut batch = batch.strict();
    batch.append_event(&make_event(run, 0))?;
    batch.append_event(&make_event(run, 1))?;
    batch.append_event(&make_event(run, 2))?;
    batch.commit()?;

    let events = journal.events_for_run(run)?;
    check_assert_eq!(events.len(), 3, "all 3 events must be durable after commit");
    Ok(())
}

#[test]
fn strict_batch_commit_failure_leaves_no_partial_records() -> crate::test_assertions::TestResult {
    let (_temp, journal) = temp_journal()?;
    let run = RunId::new(1002);

    journal.fail_next_batch_commit_for_test();

    let batch = JournalWriteBatch::new(&journal);
    let mut batch = batch.strict();
    batch.append_event(&make_event(run, 0))?;
    batch.append_event(&make_event(run, 1))?;
    batch.append_event(&make_event(run, 2))?;

    let result = batch.commit();
    check_condition!(result.is_err(), "commit should fail due to injected fault");
    check_condition!(
        matches!(result, Err(JournalError::Fjall(_))),
        "failure should be JournalError::Fjall(_), not BatchAborted"
    );

    let events = journal.events_for_run(run)?;
    check_assert_eq!(
        events.len(),
        0,
        "no events should be visible after failed commit"
    );
    Ok(())
}

#[test]
fn strict_batch_retry_after_commit_failure_is_idempotent() -> crate::test_assertions::TestResult {
    let (_temp, journal) = temp_journal()?;
    let run = RunId::new(1003);

    journal.fail_next_batch_commit_for_test();

    let batch = JournalWriteBatch::new(&journal);
    let mut batch = batch.strict();
    batch.append_event(&make_event(run, 0))?;
    batch.append_event(&make_event(run, 1))?;
    let first = batch.commit();
    check_condition!(
        matches!(first,Err(crate::error::JournalError::Fjall(fjall::Error::Io(ref error))) if error.kind() == std::io::ErrorKind::Other),
        "expected injected commit error, got {first:?}"
    );

    let batch = JournalWriteBatch::new(&journal);
    let mut batch = batch.strict();
    batch.append_event(&make_event(run, 0))?;
    batch.append_event(&make_event(run, 1))?;
    batch.commit()?;

    let events = journal.events_for_run(run)?;
    check_assert_eq!(
        events.len(),
        2,
        "all events should be visible after successful retry"
    );
    Ok(())
}

#[test]
fn staged_events_not_visible_before_commit() -> crate::test_assertions::TestResult {
    let (_temp, journal) = temp_journal()?;
    let run = RunId::new(1004);

    let batch = JournalWriteBatch::new(&journal);
    let mut batch = batch.strict();
    batch.append_event(&make_event(run, 0))?;
    batch.append_event(&make_event(run, 1))?;

    let events = journal.events_for_run(run)?;
    check_assert_eq!(
        events.len(),
        0,
        "staged events must not be visible before commit"
    );
    Ok(())
}

#[test]
fn aborted_batch_commit_returns_batch_aborted() -> crate::test_assertions::TestResult {
    let (_temp, journal) = temp_journal()?;
    let run = RunId::new(1005);
    let event = make_event(run, 0);

    let batch = JournalWriteBatch::new(&journal);
    let mut batch = batch.strict();
    batch.append_event(&event)?;
    batch.commit()?;

    let batch = JournalWriteBatch::new(&journal);
    let mut batch = batch.strict();
    let result = batch.append_event(&event);
    check_condition!(
        matches!(result, Err(JournalError::DuplicateEvent { .. })),
        "durable duplicate should fail"
    );
    check_condition!(
        batch.is_aborted(),
        "batch should be aborted after durable duplicate"
    );

    let commit_result = batch.commit();
    check_condition!(
        matches!(commit_result, Err(JournalError::BatchAborted)),
        "commit on aborted batch should return BatchAborted"
    );
    Ok(())
}

#[test]
fn strict_batch_across_multiple_runs_is_atomic() -> crate::test_assertions::TestResult {
    let (temp, journal) = temp_journal()?;
    let run_a = RunId::new(1010);
    let run_b = RunId::new(1011);
    let run_c = RunId::new(1012);

    let batch = JournalWriteBatch::new(&journal);
    let mut batch = batch.strict();
    batch.append_event(&make_event(run_a, 0))?;
    batch.append_event(&make_event(run_b, 0))?;
    batch.append_event(&make_event(run_c, 0))?;
    batch.append_event(&make_event(run_a, 1))?;
    batch.commit()?;

    drop(journal);
    let journal = crate::FjallJournal::open(temp.path(), None)?;
    let a_events = journal.events_for_run(run_a)?;
    let b_events = journal.events_for_run(run_b)?;
    let c_events = journal.events_for_run(run_c)?;

    check_assert_eq!(a_events.len(), 2, "run A must have both events");
    check_assert_eq!(b_events.len(), 1, "run B must have its event");
    check_assert_eq!(c_events.len(), 1, "run C must have its event");
    Ok(())
}

#[test]
fn strict_batch_survives_process_reopen() -> crate::test_assertions::TestResult {
    let (temp, journal) = temp_journal()?;
    let run = RunId::new(1020);

    let batch = JournalWriteBatch::new(&journal);
    let mut batch = batch.strict();
    for i in 0..5 {
        batch
            .append_event(&make_event(run, i))
            .map_err(|e| format!("event {i} should stage: {e}"))?;
    }
    batch.commit()?;

    drop(journal);
    let journal = crate::FjallJournal::open(temp.path(), None)?;

    let events = journal.events_for_run(run)?;
    check_assert_eq!(
        events.len(),
        5,
        "all 5 events must be durable after process reopen"
    );
    Ok(())
}
