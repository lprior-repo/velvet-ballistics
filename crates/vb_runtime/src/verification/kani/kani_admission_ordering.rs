#![forbid(unsafe_code)]
#![cfg(kani)]

use crate::RuntimeError;
use crate::shard::types::{RuntimeEvent, RuntimeState, Shard};
use std::mem::ManuallyDrop;
use std::sync::Arc;
use vb_core::ids::RunId;
use vb_storage::{EventSeq, JournalError};

fn source() -> Arc<JournalError> {
    Arc::new(match kani::any::<u8>() {
        0 => JournalError::KeyCapacity,
        1 => JournalError::DuplicateEvent {
            run: RunId::new(kani::any()),
            seq: EventSeq::new(kani::any()),
        },
        2 => JournalError::SequenceOverflow,
        3 => JournalError::WriteLockPoisoned,
        4 => JournalError::QueueFull,
        5 => JournalError::QueueCapacity,
        _ => JournalError::QueueShutdown,
    })
}

// The assertions concern the returned error and source identity. Retain
// output values for the life of the proof to avoid exploring destructors
// for recursive JournalError / TrimError variants outside that contract.
#[kani::proof]
fn kani_admission_error_conversion() {
    let original = ManuallyDrop::new(source());
    let converted = ManuallyDrop::new(RuntimeError::admission_header_persistence_failed(
        RuntimeError::StorageJournalAppend {
            source: Arc::clone(&original),
        },
    ));
    let RuntimeError::AdmissionHeaderPersistenceFailed { source } = &*converted else {
        panic!("wrong persistence error");
    };
    assert!(Arc::ptr_eq(source, &original));
    let again = ManuallyDrop::new(RuntimeError::admission_header_persistence_failed(
        RuntimeError::AdmissionHeaderPersistenceFailed {
            source: Arc::clone(source),
        },
    ));
    assert!(
        matches!(&*again, RuntimeError::AdmissionHeaderPersistenceFailed{source} if Arc::ptr_eq(source,&original))
    );
}

#[kani::proof]
fn kani_admission_run_submitted_before_insert() {
    let event = RuntimeEvent::Submit;
    assert_eq!(event.target(), Some(RuntimeState::Initial));
    assert!(!event.is_terminal());
    assert!(!event.is_resumable());
}

// Actual append-failure rollback is exercised by both reject-header fixtures
// in shard/tests/chunk_013.rs. Verify sequence exhaustion independently here.
// Retain the result for the same reason as the conversion proof above.
#[kani::proof]
fn kani_admission_run_submitted_failure() {
    let first = EventSeq::new(kani::any());
    let count: usize = kani::any();
    let end = u128::from(first.get()) + count as u128;
    let result = ManuallyDrop::new(Shard::journal_sequence_after(first, count));
    if end > u128::from(u64::MAX) {
        assert!(result.is_err());
    } else {
        assert!(matches!(&*result,Ok(seq) if u128::from(seq.get()) == end));
    }
}

#[kani::proof]
fn kani_admission_error_path_coverage() {
    // Only storage errors are promoted to header persistence failures.
    let capacity = kani::any();
    let error = RuntimeError::ActiveRunCapacityExceeded { capacity };
    assert!(
        matches!(RuntimeError::admission_header_persistence_failed(error),
        RuntimeError::ActiveRunCapacityExceeded{capacity:observed} if observed == capacity)
    );
}
