#![forbid(unsafe_code)]
use super::*;

#[test]
fn cross_batch_duplicate_is_rejected_with_duplicate_event() -> crate::test_assertions::TestResult {
    let (_temp, journal) = temp_journal()?;
    let run = RunId::new(300);
    let event = make_event(run, 0);

    let mut b1 = JournalWriteBatch::new(&journal);
    b1.append_event(&event)?;
    b1.commit()?;

    let mut b2 = JournalWriteBatch::new(&journal);
    let result = b2.append_event(&event);
    check_condition!(
        matches!(result, Err(JournalError::DuplicateEvent { .. })),
        "cross-batch duplicate must be DuplicateEvent, got {result:?}"
    );
    Ok(())
}

#[test]
fn duplicate_event_aborts_batch() -> crate::test_assertions::TestResult {
    let (_temp, journal) = temp_journal()?;
    let run = RunId::new(301);
    let event = make_event(run, 0);

    let mut b1 = JournalWriteBatch::new(&journal);
    b1.append_event(&event)?;
    b1.commit()?;

    let mut b2 = JournalWriteBatch::new(&journal);
    let result = b2.append_event(&event);
    check_condition!(matches!(result, Err(JournalError::DuplicateEvent { .. })));
    check_assert_eq!(b2.len(), 0, "aborted batch must report len 0");
    Ok(())
}

#[test]
fn e2e_full_lifecycle_append_to_limit_commit() -> crate::test_assertions::TestResult {
    let (_temp, journal) = temp_journal()?;
    let run = RunId::new(400);
    let mut batch = JournalWriteBatch::new(&journal);

    for i in 0..MAX_BATCH_COUNT {
        batch.append_event(&make_event(run, u64::try_from(i)?))?;
    }
    let result = batch.append_event(&make_event(run, u64::try_from(MAX_BATCH_COUNT)?));
    check_condition!(matches!(result, Err(JournalError::QueueFull)));

    batch.commit()?;

    let events = journal.events_for_run(run)?;
    check_assert_eq!(events.len(), MAX_BATCH_COUNT);
    Ok(())
}

#[test]
fn e2e_many_events_under_limit_committed_and_replayable() -> crate::test_assertions::TestResult {
    let (_temp, journal) = temp_journal()?;
    let run = RunId::new(401);
    let mut batch = journal.batch();

    let count = 50;
    for i in 0..count {
        batch.append_event(&make_event(run, i))?;
    }
    check_assert_eq!(batch.len(), usize::try_from(count)?);
    batch.commit()?;

    let events = journal.events_for_run(run)?;
    check_assert_eq!(events.len(), usize::try_from(count)?);
    check_assert_eq!(
        (*events.first().ok_or("events fixture index out of range")?).run_id(),
        run
    );
    Ok(())
}

#[test]
fn e2e_aborted_batch_commit_returns_typed_batch_aborted_error() -> crate::test_assertions::TestResult
{
    let (_temp, journal) = temp_journal()?;
    let run = RunId::new(402);
    let event = make_event(run, 0);

    let mut batch1 = JournalWriteBatch::new(&journal);
    batch1.append_event(&event)?;
    batch1.commit()?;

    let mut batch2 = JournalWriteBatch::new(&journal);
    let result = batch2.append_event(&event);
    check_condition!(
        matches!(result, Err(JournalError::DuplicateEvent { run: _, seq: _ })),
        "duplicate event must produce DuplicateEvent error, got {result:?}"
    );
    let commit_result = batch2.commit();
    check_condition!(
        matches!(commit_result, Err(JournalError::BatchAborted)),
        "aborted batch commit must return Err(JournalError::BatchAborted), got {commit_result:?}"
    );

    let events = journal.events_for_run(run)?;
    check_assert_eq!(
        events.len(),
        1,
        "only one event must persist after aborted batch"
    );
    Ok(())
}

#[test]
fn append_strict_batch_atomicity_rolls_back_on_duplicate() -> crate::test_assertions::TestResult {
    let (_temp, journal) = temp_journal()?;
    let run = RunId::new(900);
    let seed = make_event(run, 0);

    let mut seed_batch = JournalWriteBatch::new(&journal);
    seed_batch.append_event(&seed)?;
    seed_batch.commit()?;

    let colliding = vec![make_event(run, 0), make_event(run, 1), make_event(run, 2)];
    let result = journal.append_strict_batch(&colliding);
    check_condition!(
        matches!(result, Err(JournalError::DuplicateEvent { .. })),
        "strict batch with collision must surface DuplicateEvent, got {result:?}"
    );

    let events = journal.events_for_run(run)?;
    check_assert_eq!(
        events.len(),
        1,
        "collision must roll back the entire strict batch; expected only seeded seq=0, got {events:?}"
    );
    Ok(())
}

#[test]
fn e2e_mixed_accept_reject_batch_produces_correct_result() -> crate::test_assertions::TestResult {
    let (_temp, journal) = temp_journal()?;
    let run = RunId::new(403);
    let mut batch = journal.batch();

    for i in 0..10 {
        batch.append_event(&make_event(run, i))?;
    }

    for i in 10..MAX_BATCH_COUNT {
        batch.append_event(&make_event(run, u64::try_from(i)?))?;
    }

    let result = batch.append_event(&make_event(run, u64::try_from(MAX_BATCH_COUNT)?));
    check_condition!(matches!(result, Err(JournalError::QueueFull)));

    batch.commit()?;
    let events = journal.events_for_run(run)?;
    check_assert_eq!(
        events.len(),
        MAX_BATCH_COUNT,
        "exactly MAX_BATCH_COUNT events must be persisted"
    );
    Ok(())
}

#[test]
fn batch_len_at_zero_on_fresh_batch() -> crate::test_assertions::TestResult {
    let (_temp, journal) = temp_journal()?;
    let batch = journal.batch();
    check_assert_eq!(batch.len(), 0);
    check_condition!(batch.is_empty());
    Ok(())
}

#[test]
fn batch_len_at_one_after_single_append() -> crate::test_assertions::TestResult {
    let (_temp, journal) = temp_journal()?;
    let mut batch = journal.batch();
    batch.append_event(&make_event(RunId::new(500), 0))?;
    check_assert_eq!(batch.len(), 1);
    check_condition!(!batch.is_empty());
    Ok(())
}

#[test]
fn batch_is_empty_equals_len_zero_invariant() -> crate::test_assertions::TestResult {
    let (_temp, journal) = temp_journal()?;
    let mut batch = journal.batch();

    check_assert_eq!((batch.len(), batch.is_empty()), (0, true));

    batch.append_event(&make_event(RunId::new(501), 0))?;
    check_assert_eq!((batch.len(), batch.is_empty()), (1, false));

    batch.append_event(&make_event(RunId::new(502), 1))?;
    check_assert_eq!((batch.len(), batch.is_empty()), (2, false));
    Ok(())
}

#[test]
fn multiple_events_with_different_run_ids_committed_correctly() -> crate::test_assertions::TestResult
{
    let (_temp, journal) = temp_journal()?;
    let run1 = RunId::new(600);
    let run2 = RunId::new(601);
    let mut batch = journal.batch();

    batch.append_event(&make_event(run1, 0))?;
    batch.append_event(&make_event(run1, 1))?;
    batch.append_event(&make_event(run2, 0))?;
    batch.append_event(&make_event(run2, 1))?;

    batch.commit()?;

    let events1 = journal.events_for_run(run1)?;
    let events2 = journal.events_for_run(run2)?;
    check_assert_eq!(events1.len(), 2);
    check_assert_eq!(events2.len(), 2);
    Ok(())
}

#[test]
fn cross_keyspace_batch_commit_preserves_all_operations() -> crate::test_assertions::TestResult {
    let (_temp, journal) = temp_journal()?;
    let run = RunId::new(700);
    let mut batch = journal.batch();

    batch.append_event(&make_event(run, 0))?;
    let header = RunHeaderRecord {
        run,
        workflow_id: WorkflowId::new(1),
        compiled_digest: WorkflowDigest::from_bytes([0xBB; DIGEST_BYTES]),
        status: 1,
        accepted_at_ms: 5000,
    };
    batch.put_run_header(&header)?;
    batch.put_status_index(IndexStatusState::Active, 100, run)?;
    batch.put_workflow_index(WorkflowId::new(1), run)?;
    batch.put_action_index(vb_core::ActionId::new(1), run, StepIdx::new(0))?;

    check_assert_eq!(batch.len(), 5);
    batch.commit()?;

    let events = journal.events_for_run(run)?;
    check_assert_eq!(events.len(), 1);
    Ok(())
}
