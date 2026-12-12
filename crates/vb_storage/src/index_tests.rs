#![forbid(unsafe_code)]
#[cfg(test)]
#[allow(
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::panic_in_result_fn,
    clippy::unwrap_used
)]
mod index_tests {
    use crate::constants::MAGIC_INDEX_RECORD;
    use crate::keys::{index_action_key, index_status_key, index_workflow_key};
    use crate::{FjallJournal, IndexStatusState, JournalError, index_records};
    use vb_core::{ActionId, RunId, StepIdx, WorkflowId};

    fn temp_journal() -> (tempfile::TempDir, FjallJournal) {
        let temp = tempfile::tempdir().expect("tempdir creation should succeed");
        let journal = FjallJournal::open(temp.path(), None).expect("journal open should succeed");
        (temp, journal)
    }

    #[test]
    fn put_status_index_stores_submitted_marker() {
        let (_temp, journal) = temp_journal();
        let run = RunId::new(1);
        journal
            .put_status_index(IndexStatusState::Submitted, 1000, run)
            .expect("put_status_index should succeed");

        let mut found = false;
        for item in journal.index_status.iter() {
            let key = item.key().expect("key should be readable");
            assert!(!key.is_empty(), "key should not be empty");
            found = true;
        }
        assert!(found, "status index should contain a marker after put");
    }

    #[test]
    fn put_status_index_stores_active_marker() {
        let (_temp, journal) = temp_journal();
        let run = RunId::new(2);
        journal
            .put_status_index(IndexStatusState::Active, 2000, run)
            .expect("put_status_index should succeed");

        let mut count = 0usize;
        for item in journal.index_status.iter() {
            let _ = item.key().expect("key ok");
            count = count.saturating_add(1);
        }
        assert_eq!(count, 1, "should have exactly 1 status marker");
    }

    #[test]
    fn put_status_index_stores_completed_marker() {
        let (_temp, journal) = temp_journal();
        let run = RunId::new(3);
        journal
            .put_status_index(IndexStatusState::Completed, 0, run)
            .expect("put_status_index should succeed");

        let mut count = 0usize;
        for item in journal.index_status.iter() {
            let _ = item.key().expect("key ok");
            count = count.saturating_add(1);
        }
        assert_eq!(count, 1, "should have exactly 1 status marker");
    }

    #[test]
    fn put_status_index_stores_custom_other_marker() {
        let (_temp, journal) = temp_journal();
        let run = RunId::new(4);
        journal
            .put_status_index(IndexStatusState::Other(42), 9999, run)
            .expect("put_status_index should succeed");

        let mut count = 0usize;
        for item in journal.index_status.iter() {
            let _ = item.key().expect("key ok");
            count = count.saturating_add(1);
        }
        assert_eq!(count, 1, "should have exactly 1 status marker");
    }

    #[test]
    fn put_workflow_index_stores_marker() {
        let (_temp, journal) = temp_journal();
        let wf = WorkflowId::new(5);
        let run = RunId::new(10);
        journal
            .put_workflow_index(wf, run)
            .expect("put_workflow_index should succeed");

        let mut count = 0usize;
        for item in journal.index_workflow.iter() {
            let _ = item.key().expect("key ok");
            count = count.saturating_add(1);
        }
        assert_eq!(count, 1, "should have exactly 1 workflow index marker");
    }

    #[test]
    fn put_workflow_index_multiple_entries() {
        let (_temp, journal) = temp_journal();
        journal
            .put_workflow_index(WorkflowId::new(1), RunId::new(100))
            .expect("put_workflow_index 1");
        journal
            .put_workflow_index(WorkflowId::new(1), RunId::new(101))
            .expect("put_workflow_index 2");
        journal
            .put_workflow_index(WorkflowId::new(2), RunId::new(200))
            .expect("put_workflow_index 3");

        let mut count = 0usize;
        for item in journal.index_workflow.iter() {
            let _ = item.key().expect("key ok");
            count = count.saturating_add(1);
        }
        assert_eq!(count, 3, "should have exactly 3 workflow index markers");
    }

    #[test]
    fn put_action_index_stores_marker() {
        let (_temp, journal) = temp_journal();
        let action = ActionId::new(7);
        let run = RunId::new(20);
        let step = StepIdx::new(0);
        journal
            .put_action_index(action, run, step)
            .expect("put_action_index should succeed");

        let mut count = 0usize;
        for item in journal.index_action.iter() {
            let _ = item.key().expect("key ok");
            count = count.saturating_add(1);
        }
        assert_eq!(count, 1, "should have exactly 1 action index marker");
    }

    #[test]
    fn put_action_index_multiple_entries_for_different_steps() {
        let (_temp, journal) = temp_journal();
        let run = RunId::new(30);
        journal
            .put_action_index(ActionId::new(1), run, StepIdx::new(0))
            .expect("put action 1");
        journal
            .put_action_index(ActionId::new(1), run, StepIdx::new(1))
            .expect("put action 1 step 1");
        journal
            .put_action_index(ActionId::new(2), run, StepIdx::new(0))
            .expect("put action 2");

        let mut count = 0usize;
        for item in journal.index_action.iter() {
            let _ = item.key().expect("key ok");
            count = count.saturating_add(1);
        }
        assert_eq!(count, 3, "should have exactly 3 action index markers");
    }

    #[test]
    fn all_three_index_types_can_coexist() {
        let (_temp, journal) = temp_journal();
        let run = RunId::new(40);
        journal
            .put_status_index(IndexStatusState::Active, 5000, run)
            .expect("status index");
        journal
            .put_workflow_index(WorkflowId::new(3), run)
            .expect("workflow index");
        journal
            .put_action_index(ActionId::new(99), run, StepIdx::new(5))
            .expect("action index");

        let status_count = journal.index_status.iter().count();
        let wf_count = journal.index_workflow.iter().count();
        let action_count = journal.index_action.iter().count();
        assert_eq!(status_count, 1);
        assert_eq!(wf_count, 1);
        assert_eq!(action_count, 1);
    }

    #[test]
    fn index_records_round_trip_through_direct_and_batch_writers() {
        let (_temp, journal) = temp_journal();
        let run = RunId::new(50);
        journal
            .put_status_index(IndexStatusState::Submitted, 7000, run)
            .expect("direct status");
        let mut batch = journal.batch();
        batch
            .put_workflow_index(WorkflowId::new(9), run)
            .expect("stage workflow");
        batch
            .put_action_index(ActionId::new(11), run, StepIdx::new(3))
            .expect("stage action");
        batch
            .put_status_index(IndexStatusState::Active, 7001, run)
            .expect("stage status");
        batch.commit().expect("commit");

        let direct = journal
            .get_status_index_record(IndexStatusState::Submitted, 7000, run)
            .expect("read")
            .expect("present");
        assert_eq!(direct.run_id, run);
        assert_eq!(
            direct.state,
            IndexStatusState::Submitted.to_u8_checked().unwrap()
        );
        let staged = journal
            .get_status_index_record(IndexStatusState::Active, 7001, run)
            .expect("read")
            .expect("present");
        assert_eq!(
            staged.state,
            IndexStatusState::Active.to_u8_checked().unwrap()
        );
        let wf = journal
            .get_workflow_index_record(WorkflowId::new(9), run)
            .expect("read")
            .expect("present");
        assert_eq!((wf.workflow_id, wf.run_id), (WorkflowId::new(9), run));
        let action = journal
            .get_action_index_record(ActionId::new(11), run, StepIdx::new(3))
            .expect("read")
            .expect("present");
        assert_eq!((action.action_id, action.run_id), (ActionId::new(11), run));
        assert_eq!(
            journal
                .get_action_index_record(ActionId::new(12), run, StepIdx::new(3))
                .expect("read"),
            None
        );
    }

    #[test]
    fn legacy_empty_markers_read_as_absent() {
        let (_temp, journal) = temp_journal();
        let run = RunId::new(51);
        let status_key = index_status_key(IndexStatusState::Active, 1, run).unwrap();
        let wf_key = index_workflow_key(WorkflowId::new(2), run).unwrap();
        let action_key = index_action_key(ActionId::new(3), run, StepIdx::new(4)).unwrap();
        journal
            .index_status
            .insert(status_key.to_vec(), Vec::<u8>::new())
            .unwrap();
        journal
            .index_workflow
            .insert(wf_key.to_vec(), Vec::<u8>::new())
            .unwrap();
        journal
            .index_action
            .insert(action_key.to_vec(), Vec::<u8>::new())
            .unwrap();

        assert_eq!(
            journal
                .get_status_index_record(IndexStatusState::Active, 1, run)
                .unwrap(),
            None
        );
        assert_eq!(
            journal
                .get_workflow_index_record(WorkflowId::new(2), run)
                .unwrap(),
            None
        );
        assert_eq!(
            journal
                .get_action_index_record(ActionId::new(3), run, StepIdx::new(4))
                .unwrap(),
            None
        );
    }

    #[test]
    fn payload_disagreeing_with_key_is_rejected() {
        let (_temp, journal) = temp_journal();
        let run = RunId::new(52);

        // Status value for Completed filed under the Active key.
        let key = index_status_key(IndexStatusState::Active, 1, run).unwrap();
        let value = index_records::status_value(IndexStatusState::Completed, run).unwrap();
        journal.index_status.insert(key.to_vec(), value).unwrap();
        assert!(matches!(
            journal.get_status_index_record(IndexStatusState::Active, 1, run),
            Err(JournalError::IndexRecordKeyMismatch {
                keyspace: "index_status",
                field: "state"
            })
        ));

        // Workflow value for workflow 8 filed under workflow 2.
        let key = index_workflow_key(WorkflowId::new(2), run).unwrap();
        let value = index_records::workflow_value(WorkflowId::new(8), run).unwrap();
        journal.index_workflow.insert(key.to_vec(), value).unwrap();
        assert!(matches!(
            journal.get_workflow_index_record(WorkflowId::new(2), run),
            Err(JournalError::IndexRecordKeyMismatch {
                keyspace: "index_workflow",
                field: "workflow_id"
            })
        ));

        // Action value for action 9 filed under action 3.
        let key = index_action_key(ActionId::new(3), run, StepIdx::new(4)).unwrap();
        let value = index_records::action_value(ActionId::new(9), run).unwrap();
        journal.index_action.insert(key.to_vec(), value).unwrap();
        assert!(matches!(
            journal.get_action_index_record(ActionId::new(3), run, StepIdx::new(4)),
            Err(JournalError::IndexRecordKeyMismatch {
                keyspace: "index_action",
                field: "action_id"
            })
        ));
    }

    #[test]
    fn value_written_for_another_run_is_rejected() {
        let (_temp, journal) = temp_journal();
        let key = index_workflow_key(WorkflowId::new(2), RunId::new(1)).unwrap();
        let value = index_records::workflow_value(WorkflowId::new(2), RunId::new(2)).unwrap();
        journal.index_workflow.insert(key.to_vec(), value).unwrap();
        assert!(matches!(
            journal.get_workflow_index_record(WorkflowId::new(2), RunId::new(1)),
            Err(JournalError::WrongRun { .. })
        ));
    }

    #[test]
    fn corrupted_or_foreign_value_is_rejected() {
        let (_temp, journal) = temp_journal();
        let run = RunId::new(53);

        // A corrupted payload byte fails the envelope digest check with the
        // typed digest error in every public index getter.
        let status_key = index_status_key(IndexStatusState::Active, 7, run).unwrap();
        let mut status_value = index_records::status_value(IndexStatusState::Active, run).unwrap();
        let status_last = status_value.len() - 1;
        status_value[status_last] ^= 0xFF;
        journal
            .index_status
            .insert(status_key.to_vec(), status_value)
            .unwrap();
        assert!(matches!(
            journal.get_status_index_record(IndexStatusState::Active, 7, run),
            Err(JournalError::PayloadDigestMismatch)
        ));

        let workflow_key = index_workflow_key(WorkflowId::new(2), run).unwrap();
        let mut workflow_value = index_records::workflow_value(WorkflowId::new(2), run).unwrap();
        let workflow_last = workflow_value.len() - 1;
        workflow_value[workflow_last] ^= 0xFF;
        journal
            .index_workflow
            .insert(workflow_key.to_vec(), workflow_value)
            .unwrap();
        assert!(matches!(
            journal.get_workflow_index_record(WorkflowId::new(2), run),
            Err(JournalError::PayloadDigestMismatch)
        ));

        let action_key = index_action_key(ActionId::new(3), run, StepIdx::new(4)).unwrap();
        let mut action_value = index_records::action_value(ActionId::new(3), run).unwrap();
        let action_last = action_value.len() - 1;
        action_value[action_last] ^= 0xFF;
        journal
            .index_action
            .insert(action_key.to_vec(), action_value.clone())
            .unwrap();
        assert!(matches!(
            journal.get_action_index_record(ActionId::new(3), run, StepIdx::new(4)),
            Err(JournalError::PayloadDigestMismatch)
        ));

        // A corrupted magic byte fails the typed magic check.
        action_value[action_last] ^= 0xFF;
        action_value[0] ^= 0xFF;
        journal
            .index_action
            .insert(action_key.to_vec(), action_value)
            .unwrap();
        assert!(matches!(
            journal.get_action_index_record(ActionId::new(3), run, StepIdx::new(4)),
            Err(JournalError::BadMagic { found })
                if found == MAGIC_INDEX_RECORD ^ 0x0000_00FF
        ));
    }

    #[test]
    fn delete_action_index_removes_enveloped_value() {
        let (_temp, journal) = temp_journal();
        let run = RunId::new(54);
        journal
            .put_action_index(ActionId::new(3), run, StepIdx::new(4))
            .unwrap();
        journal
            .delete_action_index(ActionId::new(3), run, StepIdx::new(4))
            .unwrap();
        assert_eq!(journal.index_action.iter().count(), 0);
    }
}
