#![forbid(unsafe_code)]
#[cfg(test)]
mod cases {
    use crate::constants::MAGIC_INDEX_RECORD;
    use crate::keys::{index_action_key, index_status_key, index_workflow_key};
    use crate::{FjallJournal, IndexStatusState, JournalError, index_records};
    use vb_core::{ActionId, RunId, StepIdx, WorkflowId};

    fn temp_journal() -> crate::test_assertions::TestResult<(tempfile::TempDir, FjallJournal)> {
        let temp = tempfile::tempdir()?;
        let journal = FjallJournal::open(temp.path(), None)?;
        Ok((temp, journal))
    }

    #[test]
    fn put_status_index_stores_submitted_marker() -> crate::test_assertions::TestResult {
        let (_temp, journal) = temp_journal()?;
        let run = RunId::new(1);
        journal.put_status_index(IndexStatusState::Submitted, 1000, run)?;

        let mut found = false;
        for item in journal.index_status.iter() {
            let key = item.key()?;
            check_condition!(!key.is_empty(), "key should not be empty");
            found = true;
        }
        check_condition!(found, "status index should contain a marker after put");
        Ok(())
    }

    #[test]
    fn put_status_index_stores_active_marker() -> crate::test_assertions::TestResult {
        let (_temp, journal) = temp_journal()?;
        let run = RunId::new(2);
        journal.put_status_index(IndexStatusState::Active, 2000, run)?;

        let mut count = 0usize;
        for item in journal.index_status.iter() {
            let _ = item.key()?;
            count = count.saturating_add(1);
        }
        check_assert_eq!(count, 1, "should have exactly 1 status marker");
        Ok(())
    }

    #[test]
    fn put_status_index_stores_completed_marker() -> crate::test_assertions::TestResult {
        let (_temp, journal) = temp_journal()?;
        let run = RunId::new(3);
        journal.put_status_index(IndexStatusState::Completed, 0, run)?;

        let mut count = 0usize;
        for item in journal.index_status.iter() {
            let _ = item.key()?;
            count = count.saturating_add(1);
        }
        check_assert_eq!(count, 1, "should have exactly 1 status marker");
        Ok(())
    }

    #[test]
    fn put_status_index_stores_custom_other_marker() -> crate::test_assertions::TestResult {
        let (_temp, journal) = temp_journal()?;
        let run = RunId::new(4);
        journal.put_status_index(IndexStatusState::Other(42), 9999, run)?;

        let mut count = 0usize;
        for item in journal.index_status.iter() {
            let _ = item.key()?;
            count = count.saturating_add(1);
        }
        check_assert_eq!(count, 1, "should have exactly 1 status marker");
        Ok(())
    }

    #[test]
    fn put_workflow_index_stores_marker() -> crate::test_assertions::TestResult {
        let (_temp, journal) = temp_journal()?;
        let wf = WorkflowId::new(5);
        let run = RunId::new(10);
        journal.put_workflow_index(wf, run)?;

        let mut count = 0usize;
        for item in journal.index_workflow.iter() {
            let _ = item.key()?;
            count = count.saturating_add(1);
        }
        check_assert_eq!(count, 1, "should have exactly 1 workflow index marker");
        Ok(())
    }

    #[test]
    fn put_workflow_index_multiple_entries() -> crate::test_assertions::TestResult {
        let (_temp, journal) = temp_journal()?;
        journal.put_workflow_index(WorkflowId::new(1), RunId::new(100))?;
        journal.put_workflow_index(WorkflowId::new(1), RunId::new(101))?;
        journal.put_workflow_index(WorkflowId::new(2), RunId::new(200))?;

        let mut count = 0usize;
        for item in journal.index_workflow.iter() {
            let _ = item.key()?;
            count = count.saturating_add(1);
        }
        check_assert_eq!(count, 3, "should have exactly 3 workflow index markers");
        Ok(())
    }

    #[test]
    fn put_action_index_stores_marker() -> crate::test_assertions::TestResult {
        let (_temp, journal) = temp_journal()?;
        let action = ActionId::new(7);
        let run = RunId::new(20);
        let step = StepIdx::new(0);
        journal.put_action_index(action, run, step)?;

        let mut count = 0usize;
        for item in journal.index_action.iter() {
            let _ = item.key()?;
            count = count.saturating_add(1);
        }
        check_assert_eq!(count, 1, "should have exactly 1 action index marker");
        Ok(())
    }

    #[test]
    fn put_action_index_multiple_entries_for_different_steps() -> crate::test_assertions::TestResult
    {
        let (_temp, journal) = temp_journal()?;
        let run = RunId::new(30);
        journal.put_action_index(ActionId::new(1), run, StepIdx::new(0))?;
        journal.put_action_index(ActionId::new(1), run, StepIdx::new(1))?;
        journal.put_action_index(ActionId::new(2), run, StepIdx::new(0))?;

        let mut count = 0usize;
        for item in journal.index_action.iter() {
            let _ = item.key()?;
            count = count.saturating_add(1);
        }
        check_assert_eq!(count, 3, "should have exactly 3 action index markers");
        Ok(())
    }

    #[test]
    fn all_three_index_types_can_coexist() -> crate::test_assertions::TestResult {
        let (_temp, journal) = temp_journal()?;
        let run = RunId::new(40);
        journal.put_status_index(IndexStatusState::Active, 5000, run)?;
        journal.put_workflow_index(WorkflowId::new(3), run)?;
        journal.put_action_index(ActionId::new(99), run, StepIdx::new(5))?;

        let status_count = journal.index_status.iter().count();
        let wf_count = journal.index_workflow.iter().count();
        let action_count = journal.index_action.iter().count();
        check_assert_eq!(status_count, 1);
        check_assert_eq!(wf_count, 1);
        check_assert_eq!(action_count, 1);
        Ok(())
    }

    #[test]
    fn index_records_round_trip_through_direct_and_batch_writers()
    -> crate::test_assertions::TestResult {
        let (_temp, journal) = temp_journal()?;
        let run = RunId::new(50);
        journal.put_status_index(IndexStatusState::Submitted, 7000, run)?;
        let mut batch = journal.batch();
        batch.put_workflow_index(WorkflowId::new(9), run)?;
        batch.put_action_index(ActionId::new(11), run, StepIdx::new(3))?;
        batch.put_status_index(IndexStatusState::Active, 7001, run)?;
        batch.commit()?;

        let direct = journal
            .get_status_index_record(IndexStatusState::Submitted, 7000, run)?
            .ok_or("present")?;
        check_assert_eq!(direct.run_id, run);
        check_assert_eq!(direct.state, IndexStatusState::Submitted.to_u8_checked()?);
        let staged = journal
            .get_status_index_record(IndexStatusState::Active, 7001, run)?
            .ok_or("present")?;
        check_assert_eq!(staged.state, IndexStatusState::Active.to_u8_checked()?);
        let wf = journal
            .get_workflow_index_record(WorkflowId::new(9), run)?
            .ok_or("present")?;
        check_assert_eq!((wf.workflow_id, wf.run_id), (WorkflowId::new(9), run));
        let action = journal
            .get_action_index_record(ActionId::new(11), run, StepIdx::new(3))?
            .ok_or("present")?;
        check_assert_eq!((action.action_id, action.run_id), (ActionId::new(11), run));
        check_assert_eq!(
            journal.get_action_index_record(ActionId::new(12), run, StepIdx::new(3))?,
            None
        );
        Ok(())
    }

    #[test]
    fn legacy_empty_markers_read_as_absent() -> crate::test_assertions::TestResult {
        let (_temp, journal) = temp_journal()?;
        let run = RunId::new(51);
        let status_key = index_status_key(IndexStatusState::Active, 1, run)?;
        let wf_key = index_workflow_key(WorkflowId::new(2), run)?;
        let action_key = index_action_key(ActionId::new(3), run, StepIdx::new(4))?;
        journal
            .index_status
            .insert(status_key.to_vec(), Vec::<u8>::new())?;
        journal
            .index_workflow
            .insert(wf_key.to_vec(), Vec::<u8>::new())?;
        journal
            .index_action
            .insert(action_key.to_vec(), Vec::<u8>::new())?;

        check_assert_eq!(
            journal.get_status_index_record(IndexStatusState::Active, 1, run)?,
            None
        );
        check_assert_eq!(
            journal.get_workflow_index_record(WorkflowId::new(2), run)?,
            None
        );
        check_assert_eq!(
            journal.get_action_index_record(ActionId::new(3), run, StepIdx::new(4))?,
            None
        );
        Ok(())
    }

    #[test]
    fn payload_disagreeing_with_key_is_rejected() -> crate::test_assertions::TestResult {
        let (_temp, journal) = temp_journal()?;
        let run = RunId::new(52);

        let key = index_status_key(IndexStatusState::Active, 1, run)?;
        let value = index_records::status_value(IndexStatusState::Completed, run)?;
        journal.index_status.insert(key.to_vec(), value)?;
        check_condition!(matches!(
            journal.get_status_index_record(IndexStatusState::Active, 1, run),
            Err(JournalError::IndexRecordKeyMismatch {
                keyspace: "index_status",
                field: "state"
            })
        ));

        let key = index_workflow_key(WorkflowId::new(2), run)?;
        let value = index_records::workflow_value(WorkflowId::new(8), run)?;
        journal.index_workflow.insert(key.to_vec(), value)?;
        check_condition!(matches!(
            journal.get_workflow_index_record(WorkflowId::new(2), run),
            Err(JournalError::IndexRecordKeyMismatch {
                keyspace: "index_workflow",
                field: "workflow_id"
            })
        ));

        let key = index_action_key(ActionId::new(3), run, StepIdx::new(4))?;
        let value = index_records::action_value(ActionId::new(9), run)?;
        journal.index_action.insert(key.to_vec(), value)?;
        check_condition!(matches!(
            journal.get_action_index_record(ActionId::new(3), run, StepIdx::new(4)),
            Err(JournalError::IndexRecordKeyMismatch {
                keyspace: "index_action",
                field: "action_id"
            })
        ));
        Ok(())
    }

    #[test]
    fn value_written_for_another_run_is_rejected() -> crate::test_assertions::TestResult {
        let (_temp, journal) = temp_journal()?;
        let key = index_workflow_key(WorkflowId::new(2), RunId::new(1))?;
        let value = index_records::workflow_value(WorkflowId::new(2), RunId::new(2))?;
        journal.index_workflow.insert(key.to_vec(), value)?;
        check_condition!(matches!(
            journal.get_workflow_index_record(WorkflowId::new(2), RunId::new(1)),
            Err(JournalError::WrongRun { .. })
        ));
        Ok(())
    }

    #[test]
    fn corrupted_or_foreign_value_is_rejected() -> crate::test_assertions::TestResult {
        let (_temp, journal) = temp_journal()?;
        let run = RunId::new(53);

        let status_key = index_status_key(IndexStatusState::Active, 7, run)?;
        let mut status_value = index_records::status_value(IndexStatusState::Active, run)?;
        let status_last = status_value.len() - 1;
        *status_value
            .get_mut(status_last)
            .ok_or("status_value fixture index out of range")? ^= 0xFF;
        journal
            .index_status
            .insert(status_key.to_vec(), status_value)?;
        check_condition!(matches!(
            journal.get_status_index_record(IndexStatusState::Active, 7, run),
            Err(JournalError::PayloadDigestMismatch)
        ));

        let workflow_key = index_workflow_key(WorkflowId::new(2), run)?;
        let mut workflow_value = index_records::workflow_value(WorkflowId::new(2), run)?;
        let workflow_last = workflow_value.len() - 1;
        *workflow_value
            .get_mut(workflow_last)
            .ok_or("workflow_value fixture index out of range")? ^= 0xFF;
        journal
            .index_workflow
            .insert(workflow_key.to_vec(), workflow_value)?;
        check_condition!(matches!(
            journal.get_workflow_index_record(WorkflowId::new(2), run),
            Err(JournalError::PayloadDigestMismatch)
        ));

        let action_key = index_action_key(ActionId::new(3), run, StepIdx::new(4))?;
        let mut action_value = index_records::action_value(ActionId::new(3), run)?;
        let action_last = action_value.len() - 1;
        *action_value
            .get_mut(action_last)
            .ok_or("action_value fixture index out of range")? ^= 0xFF;
        journal
            .index_action
            .insert(action_key.to_vec(), action_value.clone())?;
        check_condition!(matches!(
            journal.get_action_index_record(ActionId::new(3), run, StepIdx::new(4)),
            Err(JournalError::PayloadDigestMismatch)
        ));

        *action_value
            .get_mut(action_last)
            .ok_or("action_value fixture index out of range")? ^= 0xFF;
        *action_value
            .get_mut(0)
            .ok_or("action_value fixture index out of range")? ^= 0xFF;
        journal
            .index_action
            .insert(action_key.to_vec(), action_value)?;
        check_condition!(matches!(
            journal.get_action_index_record(ActionId::new(3), run, StepIdx::new(4)),
            Err(JournalError::BadMagic { found })
                if found == MAGIC_INDEX_RECORD ^ 0x0000_00FF
        ));
        Ok(())
    }

    #[test]
    fn delete_action_index_removes_enveloped_value() -> crate::test_assertions::TestResult {
        let (_temp, journal) = temp_journal()?;
        let run = RunId::new(54);
        journal.put_action_index(ActionId::new(3), run, StepIdx::new(4))?;
        journal.delete_action_index(ActionId::new(3), run, StepIdx::new(4))?;
        check_assert_eq!(journal.index_action.iter().count(), 0);
        Ok(())
    }
}
