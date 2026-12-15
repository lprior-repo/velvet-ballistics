#![forbid(unsafe_code)]
use super::*;

#[test]
fn new_batch_is_empty_with_zero_length() -> crate::test_assertions::TestResult {
    let (_temp, journal) = temp_journal()?;
    let batch = JournalWriteBatch::new(&journal);
    check_condition!(batch.is_empty(), "newly constructed batch must be empty");
    check_assert_eq!(
        batch.len(),
        0,
        "newly constructed batch must report length 0"
    );
    Ok(())
}

#[test]
fn new_batch_from_journal_batch_method_is_empty() -> crate::test_assertions::TestResult {
    let (_temp, journal) = temp_journal()?;
    let batch = journal.batch();
    check_condition!(batch.is_empty());
    check_assert_eq!(batch.len(), 0);
    Ok(())
}

#[test]
fn len_increments_after_each_append_event() -> crate::test_assertions::TestResult {
    let (_temp, journal) = temp_journal()?;
    let run = RunId::new(1);
    let mut batch = JournalWriteBatch::new(&journal);

    batch.append_event(&make_event(run, 0))?;
    check_assert_eq!(batch.len(), 1);
    check_condition!(!batch.is_empty());

    batch.append_event(&make_event(run, 1))?;
    check_assert_eq!(batch.len(), 2);

    batch.append_event(&make_event(run, 2))?;
    check_assert_eq!(batch.len(), 3);
    Ok(())
}

#[test]
fn len_increments_after_put_run_header() -> crate::test_assertions::TestResult {
    let (_temp, journal) = temp_journal()?;
    let mut batch = JournalWriteBatch::new(&journal);
    batch.put_run_header(&make_run_header(RunId::new(10)))?;
    check_assert_eq!(batch.len(), 1);
    check_condition!(!batch.is_empty());
    Ok(())
}

#[test]
fn len_increments_after_put_status_index() -> crate::test_assertions::TestResult {
    let (_temp, journal) = temp_journal()?;
    let run = RunId::new(20);
    let mut batch = JournalWriteBatch::new(&journal);
    batch.put_status_index(IndexStatusState::Active, 12345, run)?;
    check_assert_eq!(batch.len(), 1);
    Ok(())
}

#[test]
fn len_increments_after_put_workflow_index() -> crate::test_assertions::TestResult {
    let (_temp, journal) = temp_journal()?;
    let wf = WorkflowId::new(5);
    let run = RunId::new(30);
    let mut batch = JournalWriteBatch::new(&journal);
    batch.put_workflow_index(wf, run)?;
    check_assert_eq!(batch.len(), 1);
    Ok(())
}

#[test]
fn len_increments_after_put_action_index() -> crate::test_assertions::TestResult {
    let (_temp, journal) = temp_journal()?;
    let action = vb_core::ActionId::new(99);
    let run = RunId::new(40);
    let step = StepIdx::new(0);
    let mut batch = JournalWriteBatch::new(&journal);
    batch.put_action_index(action, run, step)?;
    check_assert_eq!(batch.len(), 1);
    Ok(())
}

#[test]
fn empty_batch_commit_succeeds() -> crate::test_assertions::TestResult {
    let (_temp, journal) = temp_journal()?;
    let batch = JournalWriteBatch::new(&journal);
    let result = batch.commit();
    check_condition!(
        result.is_ok(),
        "committing an empty batch should succeed, got {:?}",
        result
    );
    Ok(())
}
