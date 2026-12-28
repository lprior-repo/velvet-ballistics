#![forbid(unsafe_code)]

use proptest::prelude::*;
use proptest::test_runner::TestCaseError;
use vb_core::{RunId, WorkflowDigest};
use vb_storage::batch::JournalWriteBatch;
use vb_storage::codec::encode_record;
use vb_storage::constants::{MAGIC_JOURNAL_EVENT, MAX_JOURNAL_EVENT_PAYLOAD_BYTES};
use vb_storage::events::JournalEvent;
use vb_storage::records::RecordKind;
use vb_storage::{EventSeq, JournalError};

mod common;
use common::{fresh_scope, shared_journal};

fn make_event(run: u64, seq: u64) -> JournalEvent {
    JournalEvent::RunAccepted {
        run: RunId::new(run),
        seq: EventSeq::new(seq),
        workflow: WorkflowDigest::from_bytes([0u8; 32]),
    }
}

proptest! {
    #[test]
    fn ps004_rejection_preserves(run in 1u64..1000u64, seq in 0u64..100u64) {
        let run = fresh_scope() | run;
        let journal = shared_journal()?;
        let event = make_event(run, seq);
        let mut b1 = JournalWriteBatch::new(journal);
        for earlier in 0..seq {
            b1.append_event(&make_event(run, earlier))
                .map_err(|error| TestCaseError::fail(format!("append failed: {error}")))?;
        }
        b1.append_event(&event)
            .map_err(|error| TestCaseError::fail(format!("append failed: {error}")))?;
        b1.commit()
            .map_err(|error| TestCaseError::fail(format!("commit failed: {error}")))?;
        let mut b2 = JournalWriteBatch::new(journal);
        prop_assert_eq!(b2.len(), 0);
        let result = b2.append_event(&event);
        prop_assert!(result.is_err());
        prop_assert_eq!(b2.len(), 0);
    }
    #[test]
    fn ps004_no_persist(run in 1u64..1000u64) {
        let run = fresh_scope() | run;
        let journal = shared_journal()?;
        let event = make_event(run, 0);
        let mut batch = JournalWriteBatch::new(journal);
        batch
            .append_event(&event)
            .map_err(|error| TestCaseError::fail(format!("append failed: {error}")))?;
        batch
            .commit()
            .map_err(|error| TestCaseError::fail(format!("commit failed: {error}")))?;
        let mut b2 = JournalWriteBatch::new(journal);
        let append_result = b2.append_event(&event);
        let duplicate_event = matches!(append_result, Err(JournalError::DuplicateEvent { .. }));
        prop_assert!(duplicate_event);
        prop_assert!(b2.is_aborted());
        let commit_result = b2.commit();
        prop_assert!(matches!(commit_result, Err(JournalError::BatchAborted)));
        let events = journal
            .events_for_run(RunId::new(run))
            .map_err(|error| TestCaseError::fail(format!("replay failed: {error}")))?;
        prop_assert_eq!(events.len(), 1);
    }
    #[test]
    fn ps004_encode_det(run in 1u64..1000u64, seq in 0u64..100u64) {
        let event = make_event(run, seq);
        let r1 = encode_record(
            MAGIC_JOURNAL_EVENT, RecordKind::RunAccepted, seq,
            &event, MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
        );
        let r2 = encode_record(
            MAGIC_JOURNAL_EVENT, RecordKind::RunAccepted, seq,
            &event, MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
        );
        if let (Ok(v1), Ok(v2)) = (r1, r2) {
            prop_assert_eq!(v1, v2);
        }
    }
    #[test]
    fn ps004_len_mono(events in proptest::collection::vec((1u64..100u64, 0u64..50u64), 0..10)) {
        let scope = fresh_scope();
        let mut batch = JournalWriteBatch::new(shared_journal()?);
        let mut prev = 0usize;
        for (run, seq) in events {
            let event = make_event(scope | run, seq);
            if batch.append_event(&event).is_ok() {
                prop_assert!(batch.len() > prev);
                prev = batch.len();
            }
        }
    }
    #[test]
    fn ps004_empty_commit_after_rej(run in 1u64..1000u64, seq in 0u64..100u64) {
        let run = fresh_scope() | run;
        let journal = shared_journal()?;
        let event = make_event(run, seq);
        let mut batch = JournalWriteBatch::new(journal);
        for earlier in 0..seq {
            batch.append_event(&make_event(run, earlier))
                .map_err(|error| TestCaseError::fail(format!("append failed: {error}")))?;
        }
        batch
            .append_event(&event)
            .map_err(|error| TestCaseError::fail(format!("append failed: {error}")))?;
        batch
            .commit()
            .map_err(|error| TestCaseError::fail(format!("commit failed: {error}")))?;
        let mut b2 = JournalWriteBatch::new(journal);
        let append_result = b2.append_event(&event);
        let duplicate_event = matches!(append_result, Err(JournalError::DuplicateEvent { .. }));
        prop_assert!(duplicate_event);
        prop_assert!(b2.is_aborted());
        let commit_result = b2.commit();
        prop_assert!(matches!(commit_result, Err(JournalError::BatchAborted)));
    }
}
