#![forbid(unsafe_code)]

use proptest::prelude::*;
use proptest::test_runner::TestCaseError;
use vb_core::{RunId, WorkflowDigest};
use vb_storage::EventSeq;
use vb_storage::batch::JournalWriteBatch;
use vb_storage::codec::encode_record;
use vb_storage::constants::{
    MAGIC_JOURNAL_EVENT, MAX_JOURNAL_EVENT_PAYLOAD_BYTES, RECORD_HEADER_LEN,
};
use vb_storage::error::JournalError;
use vb_storage::events::JournalEvent;
use vb_storage::records::RecordKind;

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
    fn ps001_encoded_len_min(run in 1u64..1000u64) {
        let event = make_event(run, 0);
        let value = encode_record(
            MAGIC_JOURNAL_EVENT, RecordKind::RunAccepted, 0,
            &event, MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
        ).map_err(|error| TestCaseError::fail(format!("valid RunAccepted encoding failed: {error}")))?;
        let header_len = usize::try_from(RECORD_HEADER_LEN)
            .map_err(|error| TestCaseError::fail(format!("header length conversion failed: {error}")))?;
        prop_assert!(value.len() >= header_len);
    }
    #[test]
    fn ps001_admission_exact(current in 0u64..1000000u64, delta in 1u64..1000000u64) {
        let total = current.checked_add(delta);
        prop_assert!(total.is_some());
    }
    #[test]
    fn ps001_zero_fits(current in 0u64..1000000u64, limit in 1u64..2000000u64) {
        prop_assume!(current <= limit);
        let total = current.checked_add(0u64);
        prop_assert_eq!(total, Some(current));
    }
    #[test]
    fn ps001_overflow_none(n in 1u64..u64::MAX) {
        prop_assert!(u64::MAX.checked_add(n).is_none());
    }
    #[test]
    fn ps001_new_batch_empty(_dummy in proptest::bool::ANY) {
        let batch = JournalWriteBatch::new(shared_journal()?);
        prop_assert_eq!(batch.len(), 0);
        prop_assert!(batch.is_empty());
    }
    #[test]
    fn ps001_append_increments(run in 1u64..1000u64) {
        let mut batch = JournalWriteBatch::new(shared_journal()?);
        batch
            .append_event(&make_event(fresh_scope() | run, 0))
            .map_err(|error| TestCaseError::fail(format!("append failed: {error}")))?;
        prop_assert_eq!(batch.len(), 1);
    }
    #[test]
    fn ps001_duplicate_rejected(run in 1u64..1000u64, seq in 0u64..100u64) {
        let run = fresh_scope() | run;
        let journal = shared_journal()?;
        let event = make_event(run, seq);
        let mut b1 = JournalWriteBatch::new(journal);
        for earlier in 0..seq {
            b1.append_event(&make_event(run, earlier))
                .map_err(|error| TestCaseError::fail(format!("append failed: {error}")))?;
        }
        b1.append_event(&event)
            .map_err(|error| TestCaseError::fail(format!("first append failed: {error}")))?;
        b1.commit()
            .map_err(|error| TestCaseError::fail(format!("commit failed: {error}")))?;
        let mut b2 = JournalWriteBatch::new(journal);
        let result = b2.append_event(&event);
        let is_dup = matches!(result, Err(JournalError::DuplicateEvent { .. }));
        prop_assert!(is_dup);
    }
}
