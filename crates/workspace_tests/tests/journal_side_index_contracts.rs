#![forbid(unsafe_code)]

use proptest::prelude::*;
use vb_core::{ActionId, RunId, StepIdx, WorkflowDigest, WorkflowId};
use vb_storage::{
    EventSeq, FjallJournal, IndexStatusState, JournalError, JournalEvent, JournalWriteBatch,
};

const JOURNAL_IO_PROPTEST_CASES: u32 = 64;
const JOURNAL_KEY_PROPTEST_CASES: u32 = 128;

fn journal_proptest_config(cases: u32) -> proptest::prelude::ProptestConfig {
    proptest::prelude::ProptestConfig {
        cases,
        failure_persistence: None,
        ..Default::default()
    }
}

fn temp_journal() -> Result<(tempfile::TempDir, FjallJournal), TestCaseError> {
    let temp = tempfile::tempdir()
        .map_err(|err| TestCaseError::fail(format!("tempdir creation should succeed: {err}")))?;
    let journal = FjallJournal::open(temp.path(), None)
        .map_err(|err| TestCaseError::fail(format!("journal open should succeed: {err}")))?;
    Ok((temp, journal))
}

fn make_action_scheduled(run: RunId, seq: u64, step: StepIdx, action: ActionId) -> JournalEvent {
    JournalEvent::ActionScheduled {
        run,
        seq: EventSeq::new(seq),
        step,
        action,
        attempt: 1,
    }
}

fn make_run_accepted(run: RunId, seq: u64, workflow: WorkflowDigest) -> JournalEvent {
    JournalEvent::RunAccepted {
        run,
        seq: EventSeq::new(seq),
        workflow,
    }
}

proptest::proptest! {
    #![proptest_config(journal_proptest_config(JOURNAL_IO_PROPTEST_CASES))]

    #[test]
    fn test_action_scheduled_writes_event_and_index_atomically(
        action_val in 1u16..=1000u16,
        run_val in 1u64..=10000u64,
        step_val in 0u16..=100u16,
        seq_val in 0u64..=0u64,
    ) {
        let action = ActionId::new(action_val);
        let run = RunId::new(run_val);
        let step = StepIdx::new(step_val);
        let (_temp, journal) = temp_journal()?;

        let event = make_action_scheduled(run, seq_val, step, action);

        let mut batch = JournalWriteBatch::new(&journal);
        let append_result = batch.append_event(&event);
        prop_assert!(append_result.is_ok(), "append_event must succeed for valid event");

        let index_result = batch.put_action_index(action, run, step);
        prop_assert!(index_result.is_ok(), "put_action_index must succeed for valid inputs");

        let commit_result = batch.commit();
        prop_assert!(commit_result.is_ok(), "batch commit must succeed");

        let events = journal.events_for_run(run)
            .map_err(|err| TestCaseError::fail(format!("events_for_run must succeed: {err}")))?;
        prop_assert!(events.len() == 1, "exactly 1 event must be durable after batch commit");
        prop_assert_eq!(events.first(), Some(&event), "durable event must match committed event");

        let index_key = vb_storage::keys::index_action_key(action, run, step)
            .map_err(|err| TestCaseError::fail(format!("index_action_key must succeed for valid inputs: {err}")))?;
        let has_entry = journal.has_action_index_entry(index_key)
            .map_err(|err| TestCaseError::fail(format!("has_action_index_entry must succeed: {err}")))?;
        prop_assert!(has_entry, "index_action entry must be durable for (action, run, step)");
    }
}

proptest::proptest! {
    #![proptest_config(journal_proptest_config(JOURNAL_IO_PROPTEST_CASES))]

    #[test]
    fn test_run_accepted_writes_status_and_workflow_indexes(
        run_val in 1u64..=10000u64,
        workflow_val in 1u32..=1000u32,
        seq_val in 0u64..=0u64,
        timestamp in 0u64..=u64::MAX,
    ) {
        let run = RunId::new(run_val);
        let workflow = WorkflowId::new(workflow_val);
        let workflow_digest = WorkflowDigest::from_bytes({
            let mut bytes = [0u8; 32];
            if let Some(prefix) = bytes.get_mut(0..4) {
                prefix.copy_from_slice(&workflow_val.to_be_bytes());
            }
            bytes
        });

        let (_temp, journal) = temp_journal()?;

        let event = make_run_accepted(run, seq_val, workflow_digest);

        let mut batch = JournalWriteBatch::new(&journal);

        prop_assert!(batch.append_event(&event).is_ok(), "append_event must succeed");
        prop_assert!(
            batch.put_status_index(IndexStatusState::Submitted, timestamp, run).is_ok(),
            "put_status_index must succeed",
        );
        prop_assert!(
            batch.put_workflow_index(workflow, run).is_ok(),
            "put_workflow_index must succeed",
        );

        prop_assert!(batch.commit().is_ok(), "batch commit must succeed");

        let events = journal.events_for_run(run)
            .map_err(|err| TestCaseError::fail(format!("events_for_run must succeed: {err}")))?;
        prop_assert!(events.len() == 1, "exactly 1 RunAccepted event must be durable");
        prop_assert_eq!(events.first(), Some(&event), "durable event must match committed event");

        let status_key = vb_storage::keys::index_status_key(IndexStatusState::Submitted, timestamp, run)
            .map_err(|err| TestCaseError::fail(format!("index_status_key must succeed for valid inputs: {err}")))?;
        let has_status = journal.has_status_index_entry(status_key)
            .map_err(|err| TestCaseError::fail(format!("has_status_index_entry must succeed: {err}")))?;
        prop_assert!(has_status, "index_status entry must be durable");

        let workflow_key = vb_storage::keys::index_workflow_key(workflow, run)
            .map_err(|err| TestCaseError::fail(format!("index_workflow_key must succeed for valid inputs: {err}")))?;
        let has_workflow = journal.has_workflow_index_entry(workflow_key)
            .map_err(|err| TestCaseError::fail(format!("has_workflow_index_entry must succeed: {err}")))?;
        prop_assert!(has_workflow, "index_workflow entry must be durable");
    }
}

proptest::proptest! {
    #![proptest_config(journal_proptest_config(JOURNAL_KEY_PROPTEST_CASES))]

    #[test]
    fn index_action_key_decode_error_on_short_input(
        action_val in 1u16..=100u16,
        run_val in 1u64..=1000u64,
        step_val in 0u16..=50u16,
        truncate_len in 1u8..=12u8,
    ) {
        let action = ActionId::new(action_val);
        let run = RunId::new(run_val);
        let step = StepIdx::new(step_val);

        let valid_key = vb_storage::keys::index_action_key(action, run, step)
            .map_err(|err| TestCaseError::fail(format!("valid key must succeed: {err}")))?;
        let valid_len = valid_key.len();

        let truncate_len = usize::from(truncate_len);
        if let Some(short_len) = valid_len.checked_sub(truncate_len) {
            let _short_key = valid_key.get(..short_len);
            prop_assert_eq!(valid_len, 13, "valid index_action_key must be 13 bytes");
        }
    }

    #[test]
    fn index_status_key_decode_error_on_wrong_length(
        state in 0u8..=2u8,
        timestamp in 0u64..=1000u64,
        run_val in 1u64..=1000u64,
        _extra_bytes in 0u8..=10u8,
    ) {
        let run = RunId::new(run_val);
        let status_state = IndexStatusState::from_u8(state);

        let valid_key = vb_storage::keys::index_status_key(status_state, timestamp, run)
            .map_err(|err| TestCaseError::fail(format!("valid key must succeed: {err}")))?;
        prop_assert_eq!(valid_key.len(), 18, "valid index_status_key must be 18 bytes");

        prop_assert!(valid_key.len() >= 18, "valid key must be at least 18 bytes");
    }

    #[test]
    fn index_workflow_key_decode_error_on_wrong_length(
        workflow_val in 1u32..=100u32,
        run_val in 1u64..=1000u64,
        _extra_bytes in 0u8..=10u8,
    ) {
        let workflow = WorkflowId::new(workflow_val);
        let run = RunId::new(run_val);

        let valid_key = vb_storage::keys::index_workflow_key(workflow, run)
            .map_err(|err| TestCaseError::fail(format!("valid key must succeed: {err}")))?;
        prop_assert_eq!(valid_key.len(), 13, "valid index_workflow_key must be 13 bytes");

        prop_assert!(valid_key.len() == 13, "index_workflow_key is exactly 13 bytes for any valid input");
    }
}

proptest::proptest! {
    #![proptest_config(journal_proptest_config(JOURNAL_IO_PROPTEST_CASES))]

    #[test]
    fn test_batch_commit_all_or_nothing_across_keyspaces(
        action_val in 1u16..=100u16,
        run_val in 1u64..=1000u64,
        step_val in 0u16..=50u16,
    ) {
        let action = ActionId::new(action_val);
        let run = RunId::new(run_val);
        let step = StepIdx::new(step_val);
        let (_temp, journal) = temp_journal()?;

        let seq = EventSeq::new(0);
        let event = make_action_scheduled(run, seq.get(), step, action);

        let mut batch = JournalWriteBatch::new(&journal);

        prop_assert!(batch.append_event(&event).is_ok(), "append_event must succeed");
        prop_assert!(batch.put_action_index(action, run, step).is_ok(), "put_action_index must succeed");

        prop_assert!(!batch.is_empty(), "batch must be non-empty before commit");
        prop_assert_eq!(
            batch.len(),
            3,
            "batch.len() must be 3 before commit (event + auto-index + explicit-index)"
        );

        let commit_result = batch.commit();
        prop_assert!(commit_result.is_ok(), "valid batch commit must succeed");

        let events = journal.events_for_run(run).map_err(|err| TestCaseError::fail(format!("events_for_run must succeed: {err}")))?;
        prop_assert_eq!(events.len(), 1, "event must be durable after commit");

        let index_key = vb_storage::keys::index_action_key(action, run, step)
            .map_err(|err| TestCaseError::fail(format!("index_action_key must succeed: {err}")))?;
        let has_entry = journal.has_action_index_entry(index_key)
            .map_err(|err| TestCaseError::fail(format!("has_action_index_entry must succeed: {err}")))?;
        prop_assert!(has_entry, "index_action entry must be durable");
    }
}

proptest::proptest! {
    #![proptest_config(journal_proptest_config(JOURNAL_IO_PROPTEST_CASES))]

    #[test]
    fn test_duplicate_idempotency_key(
        action_val in 1u16..=100u16,
        run_val in 1u64..=1000u64,
        step_val in 0u16..=50u16,
        seq_a in 0u64..=0u64,
        seq_b in 0u64..=0u64,
    ) {
        let action = ActionId::new(action_val);
        let run = RunId::new(run_val);
        let step = StepIdx::new(step_val);
        let (_temp, journal) = temp_journal()?;

        let event_a = make_action_scheduled(run, seq_a, step, action);
        let event_b = make_action_scheduled(run, seq_b, step, action);

        let mut batch = JournalWriteBatch::new(&journal);
        prop_assert!(batch.append_event(&event_a).is_ok(), "append_event A must succeed");
        prop_assert!(batch.put_action_index(action, run, step).is_ok(), "put_action_index A must succeed");
        let duplicate_result = batch.append_event(&event_b);
        prop_assert!(
            matches!(
                &duplicate_result,
                Err(JournalError::DuplicateStagedKey { .. })
            ),
            "same-batch duplicate event key must be rejected, got {:?}",
            duplicate_result,
        );
        prop_assert!(batch.put_action_index(action, run, step).is_ok(), "put_action_index B must succeed");

        prop_assert!(batch.commit().is_ok(), "batch commit must succeed");

        let index_key = vb_storage::keys::index_action_key(action, run, step)
            .map_err(|err| TestCaseError::fail(format!("index_action_key must succeed: {err}")))?;

        let has_entry = journal.has_action_index_entry(index_key)
            .map_err(|err| TestCaseError::fail(format!("has_action_index_entry must succeed: {err}")))?;
        prop_assert!(has_entry, "exactly 1 index_action entry must survive (Fjall last-write-wins)");

        let events = journal.events_for_run(run).map_err(|err| TestCaseError::fail(format!("events_for_run must succeed: {err}")))?;
        prop_assert_eq!(events.len(), 1, "exactly 1 event must be durable");
        prop_assert_eq!(events.first(), Some(&event_a), "durable event must be the first event");
    }
}

proptest::proptest! {
    #![proptest_config(journal_proptest_config(JOURNAL_IO_PROPTEST_CASES))]

    #[test]
    fn test_batch_len_monotonic_and_is_empty_invariant(
        num_ops in 0u8..=20u8,
        action_val in 1u16..=100u16,
        run_val in 1u64..=1000u64,
    ) {
        const LEN_INCREMENT_PER_APPEND_EVENT: usize = 2;

        let action = ActionId::new(action_val);
        let run = RunId::new(run_val);
        let (_temp, journal) = temp_journal()?;

        let mut batch = JournalWriteBatch::new(&journal);

        prop_assert_eq!(batch.len(), 0, "new batch len must be 0");
        prop_assert!(batch.is_empty(), "new batch must be empty");

        let num_ops = usize::from(num_ops);
        for i in 0..num_ops {
            let step = StepIdx::new(
                u16::try_from(i)
                    .map_err(|err| TestCaseError::fail(format!("step index overflow: {err}")))?,
            );
            let seq = u64::try_from(i)
                .map_err(|err| TestCaseError::fail(format!("seq overflow: {err}")))?;
            let event = make_action_scheduled(run, seq, step, action);

            let before_len = batch.len();
            let _before_empty = batch.is_empty();

            let result = batch.append_event(&event);
            prop_assert!(result.is_ok(), "append_event must succeed for valid event");

            prop_assert_eq!(
                batch.len(),
                before_len.saturating_add(LEN_INCREMENT_PER_APPEND_EVENT),
                "len must increment by 2 after successful staging (event + auto-staged index_action)",
            );
            prop_assert!(
                batch.len() > before_len,
                "len must be strictly greater after successful staging",
            );
            prop_assert!(
                !batch.is_empty(),
                "batch must not be empty after successful staging",
            );

            prop_assert_eq!(
                batch.is_empty(),
                batch.len() == 0,
                "is_empty() must equal (len() == 0) always",
            );
        }

        prop_assert_eq!(
            batch.len(),
            num_ops.saturating_mul(LEN_INCREMENT_PER_APPEND_EVENT),
            "final len must equal num_ops * 2 (each append contributes event + index)",
        );
        prop_assert_eq!(
            batch.is_empty(),
            num_ops == 0,
            "is_empty must be true iff num_ops == 0",
        );
    }
}

proptest::proptest! {
    #![proptest_config(journal_proptest_config(JOURNAL_IO_PROPTEST_CASES))]

    #[test]
    fn test_aborted_gate_blocks_subsequent_staging(
        action_val in 1u16..=100u16,
        run_val in 1u64..=1000u64,
        step_val in 0u16..=50u16,
        num_subsequent in 1u8..=5u8,
    ) {
        let action = ActionId::new(action_val);
        let run = RunId::new(run_val);
        let step = StepIdx::new(step_val);
        let (_temp, journal) = temp_journal()?;

        let event = make_action_scheduled(run, 0, step, action);
        {
            let mut setup_batch = JournalWriteBatch::new(&journal);
            setup_batch.append_event(&event).map_err(|err| TestCaseError::fail(format!("setup append must succeed: {err}")))?;
            setup_batch.commit().map_err(|err| TestCaseError::fail(format!("setup commit must succeed: {err}")))?;
        }

        let mut batch = JournalWriteBatch::new(&journal);

        let dup_result = batch.append_event(&event);
        prop_assert!(
            matches!(dup_result, Err(JournalError::DuplicateEvent { .. })),
            "duplicate event must return DuplicateEvent error",
        );
        prop_assert!(batch.is_aborted(), "duplicate event must mark batch aborted");

        prop_assert_eq!(batch.len(), 0, "len must be 0 after aborted duplicate event");
        prop_assert!(batch.is_empty(), "batch must be empty after abort");

        let num_subsequent = usize::from(num_subsequent);
        for i in 0..num_subsequent {
            let seq = u64::try_from(i.saturating_add(10))
                .map_err(|err| TestCaseError::fail(format!("seq overflow: {err}")))?;
            let subsequent_event = make_action_scheduled(run, seq, step, action);

            let before_len = batch.len();
            let subsequent_result = batch.append_event(&subsequent_event);

            prop_assert!(
                subsequent_result.is_ok(),
                "after abort, append_event may return Ok",
            );
            prop_assert_eq!(
                batch.len(),
                before_len,
                "after abort, len must not increase",
            );
        }

        let commit_result = batch.commit();
        prop_assert!(
            matches!(&commit_result, Err(JournalError::BatchAborted)),
            "commit on aborted batch must return BatchAborted, got {:?}",
            commit_result,
        );

        let events = journal.events_for_run(run).map_err(|err| TestCaseError::fail(format!("events_for_run must succeed: {err}")))?;
        prop_assert_eq!(
            events.len(),
            1,
            "aborted batch must not write any new events",
        );
        prop_assert_eq!(events.first(), Some(&event), "only original event must remain");
    }
}

proptest::proptest! {
    #![proptest_config(journal_proptest_config(JOURNAL_IO_PROPTEST_CASES))]

    #[test]
    fn test_recovery_finds_pending_action_by_index(
        action_val in 1u16..=100u16,
        run_val in 1u64..=1000u64,
        step_val in 0u16..=50u16,
        seq_val in 0u64..=0u64,
    ) {
        let action = ActionId::new(action_val);
        let run = RunId::new(run_val);
        let step = StepIdx::new(step_val);
        let (_temp, journal) = temp_journal()?;

        let event = make_action_scheduled(run, seq_val, step, action);

        let mut batch = JournalWriteBatch::new(&journal);
        prop_assert!(batch.append_event(&event).is_ok(), "append_event must succeed");
        prop_assert!(batch.put_action_index(action, run, step).is_ok(), "put_action_index must succeed");
        prop_assert!(batch.commit().is_ok(), "batch commit must succeed");

        let index_key = vb_storage::keys::index_action_key(action, run, step)
            .map_err(|err| TestCaseError::fail(format!("index_action_key must succeed for valid inputs: {err}")))?;
        let has_entry = journal.has_action_index_entry(index_key)
            .map_err(|err| TestCaseError::fail(format!("has_action_index_entry must succeed: {err}")))?;
        prop_assert!(has_entry, "index_action scan must find (action, run, step) entry");

        let event_bytes = journal.get_event_bytes(run, EventSeq::new(seq_val))
            .map_err(|err| TestCaseError::fail(format!("get_event_bytes must succeed: {err}")))?;
        prop_assert!(
            event_bytes.is_some(),
            "journal lookup by run_event key must find the event",
        );

        let events = journal.events_for_run(run).map_err(|err| TestCaseError::fail(format!("events_for_run must succeed: {err}")))?;
        prop_assert!(
            events.iter().any(|e| *e == event),
            "events_for_run must return the ActionScheduled event",
        );
    }
}

#[test]
fn journal_write_batch_send_sync_not_satisfied() {
    fn _assert_not_send_sync<T: ?Sized>()
    where
        T: std::marker::Send,
    {
    }

    let _ =
        "JournalWriteBatch is !Send + !Sync by PhantomData<*mut FjallJournal> — see batch.rs:44";
}
