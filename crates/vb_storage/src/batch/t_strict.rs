#![forbid(unsafe_code)]
use super::*;

#[test]
fn batch_strict_mode_commits_successfully() {
    let (_temp, journal) = temp_journal();
    let run = RunId::new(500);
    let event = make_event(run, 0);

    let batch = JournalWriteBatch::new(&journal);
    let mut batch = batch.strict();
    batch.append_event(&event).expect("append should succeed");
    batch.commit().expect("strict commit should succeed");

    let events = journal.events_for_run(run).expect("replay should succeed");
    assert_eq!(events.len(), 1);
}

#[test]
fn empty_strict_batch_commit_succeeds() {
    let (_temp, journal) = temp_journal();
    let batch = JournalWriteBatch::new(&journal);
    let batch = batch.strict();
    assert!(batch.is_empty());
    assert_eq!(batch.len(), 0);
    batch
        .commit()
        .expect("empty strict batch commit should succeed");
}

#[test]
fn strict_batch_all_events_durable_after_commit() {
    let (_temp, journal) = temp_journal();
    let run = RunId::new(1001);

    let batch = JournalWriteBatch::new(&journal);
    let mut batch = batch.strict();
    batch
        .append_event(&make_event(run, 0))
        .expect("event 0 should stage");
    batch
        .append_event(&make_event(run, 1))
        .expect("event 1 should stage");
    batch
        .append_event(&make_event(run, 2))
        .expect("event 2 should stage");
    batch.commit().expect("strict commit should succeed");

    let events = journal.events_for_run(run).expect("replay should succeed");
    assert_eq!(events.len(), 3, "all 3 events must be durable after commit");
}

#[test]
fn strict_batch_commit_failure_leaves_no_partial_records() {
    let (_temp, journal) = temp_journal();
    let run = RunId::new(1002);

    journal.fail_next_batch_commit_for_test();

    let batch = JournalWriteBatch::new(&journal);
    let mut batch = batch.strict();
    batch
        .append_event(&make_event(run, 0))
        .expect("event 0 should stage");
    batch
        .append_event(&make_event(run, 1))
        .expect("event 1 should stage");
    batch
        .append_event(&make_event(run, 2))
        .expect("event 2 should stage");

    let result = batch.commit();
    assert!(result.is_err(), "commit should fail due to injected fault");
    assert!(
        matches!(result, Err(JournalError::Fjall(_))),
        "failure should be JournalError::Fjall(_), not BatchAborted"
    );

    let events = journal.events_for_run(run).expect("replay should succeed");
    assert_eq!(
        events.len(),
        0,
        "no events should be visible after failed commit"
    );
}

#[test]
fn strict_batch_retry_after_commit_failure_is_idempotent() {
    let (_temp, journal) = temp_journal();
    let run = RunId::new(1003);

    journal.fail_next_batch_commit_for_test();

    let batch = JournalWriteBatch::new(&journal);
    let mut batch = batch.strict();
    batch
        .append_event(&make_event(run, 0))
        .expect("event 0 should stage");
    batch
        .append_event(&make_event(run, 1))
        .expect("event 1 should stage");
    batch.commit().expect_err("first commit should fail");

    let batch = JournalWriteBatch::new(&journal);
    let mut batch = batch.strict();
    batch
        .append_event(&make_event(run, 0))
        .expect("retry event 0 should stage");
    batch
        .append_event(&make_event(run, 1))
        .expect("retry event 1 should stage");
    batch.commit().expect("retry commit should succeed");

    let events = journal.events_for_run(run).expect("replay should succeed");
    assert_eq!(
        events.len(),
        2,
        "all events should be visible after successful retry"
    );
}

#[test]
fn staged_events_not_visible_before_commit() {
    let (_temp, journal) = temp_journal();
    let run = RunId::new(1004);

    let batch = JournalWriteBatch::new(&journal);
    let mut batch = batch.strict();
    batch
        .append_event(&make_event(run, 0))
        .expect("event 0 should stage");
    batch
        .append_event(&make_event(run, 1))
        .expect("event 1 should stage");

    let events = journal.events_for_run(run).expect("replay should succeed");
    assert_eq!(
        events.len(),
        0,
        "staged events must not be visible before commit"
    );
}

#[test]
fn aborted_batch_commit_returns_batch_aborted() {
    let (_temp, journal) = temp_journal();
    let run = RunId::new(1005);
    let event = make_event(run, 0);

    let batch = JournalWriteBatch::new(&journal);
    let mut batch = batch.strict();
    batch
        .append_event(&event)
        .expect("first append should succeed");
    batch.commit().expect("first commit should succeed");

    let batch = JournalWriteBatch::new(&journal);
    let mut batch = batch.strict();
    let result = batch.append_event(&event);
    assert!(
        matches!(result, Err(JournalError::DuplicateEvent { .. })),
        "durable duplicate should fail"
    );
    assert!(
        batch.is_aborted(),
        "batch should be aborted after durable duplicate"
    );

    let commit_result = batch.commit();
    assert!(
        matches!(commit_result, Err(JournalError::BatchAborted)),
        "commit on aborted batch should return BatchAborted"
    );
}

#[test]
fn strict_batch_across_multiple_runs_is_atomic() {
    let (temp, journal) = temp_journal();
    let run_a = RunId::new(1010);
    let run_b = RunId::new(1011);
    let run_c = RunId::new(1012);

    let batch = JournalWriteBatch::new(&journal);
    let mut batch = batch.strict();
    batch
        .append_event(&make_event(run_a, 0))
        .expect("run A event should stage");
    batch
        .append_event(&make_event(run_b, 0))
        .expect("run B event should stage");
    batch
        .append_event(&make_event(run_c, 0))
        .expect("run C event should stage");
    batch
        .append_event(&make_event(run_a, 1))
        .expect("run A event 1 should stage");
    batch.commit().expect("strict commit should succeed");

    drop(journal);
    let journal = crate::FjallJournal::open(temp.path(), None).expect("reopen should succeed");
    let a_events = journal
        .events_for_run(run_a)
        .expect("replay A should succeed");
    let b_events = journal
        .events_for_run(run_b)
        .expect("replay B should succeed");
    let c_events = journal
        .events_for_run(run_c)
        .expect("replay C should succeed");

    assert_eq!(a_events.len(), 2, "run A must have both events");
    assert_eq!(b_events.len(), 1, "run B must have its event");
    assert_eq!(c_events.len(), 1, "run C must have its event");
}

#[test]
fn strict_batch_survives_process_reopen() {
    let (temp, journal) = temp_journal();
    let run = RunId::new(1020);

    let batch = JournalWriteBatch::new(&journal);
    let mut batch = batch.strict();
    for i in 0..5 {
        batch
            .append_event(&make_event(run, i))
            .expect(&format!("event {} should stage", i));
    }
    batch.commit().expect("strict commit should succeed");

    drop(journal);
    let journal =
        crate::FjallJournal::open(temp.path(), None).expect("reopened journal should be readable");

    let events = journal.events_for_run(run).expect("replay should succeed");
    assert_eq!(
        events.len(),
        5,
        "all 5 events must be durable after process reopen"
    );
}
