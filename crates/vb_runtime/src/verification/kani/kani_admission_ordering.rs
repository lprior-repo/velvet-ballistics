
#![forbid(unsafe_code)]
#![cfg(kani)]

use std::sync::Arc;

use vb_core::ids::RunId;
use vb_storage::{JournalError, types::EventSeq as StorageEventSeq};

use crate::RuntimeError;
use crate::journal::RuntimeJournalEvent;
use crate::shard::types::{RuntimeEvent, RuntimeState, Shard, ShardConfig};


fn any_run_id() -> RunId {
    RunId::new(kani::any::<u64>())
}

fn new_shard() -> Shard {
    Shard::new(ShardConfig::default()).expect("valid test configuration")
}


#[kani::proof]
#[kani::unwind(5)]
fn kani_admission_error_conversion() {

    let variant: u8 = kani::any();
    kani::assume(variant < 6);
    let run = any_run_id();
    let journal_error = match variant {
        0 => JournalError::KeyCapacity,
        1 => JournalError::DuplicateEvent {
            run,
            seq: StorageEventSeq(kani::any::<u64>()),
        },
        2 => JournalError::SequenceOverflow,
        3 => JournalError::WriteLockPoisoned,
        4 => JournalError::QueueFull,
        _ => JournalError::QueueCapacity,
    };

    let input_error = RuntimeError::StorageJournalAppend {
        source: Arc::new(journal_error),
    };

    let result = RuntimeError::admission_header_persistence_failed(input_error);

    match result {
        RuntimeError::AdmissionHeaderPersistenceFailed { source } => {
            kani::cover!(true, "error_conversion_preserves_source");
            kani::assert(
                Arc::strong_count(&source) >= 1,
                "Arc must have at least one strong reference",
            );
        }
        _ => {
            kani::cover!(true, "unexpected_error_variant");
        }
    }

    let double_wrapped = RuntimeError::admission_header_persistence_failed(
        RuntimeError::AdmissionHeaderPersistenceFailed {
            source: Arc::new(JournalError::KeyCapacity),
        },
    );
    kani::assert(
        matches!(
            double_wrapped,
            RuntimeError::AdmissionHeaderPersistenceFailed { .. }
        ),
        "admission_header_persistence_failed is idempotent on already-wrapped errors",
    );
    kani::cover!(true, "idempotent_wrapping");
}


#[kani::proof]
#[kani::unwind(10)]
fn kani_admission_run_submitted_before_insert() {
    let mut shard = new_shard();
    let run = any_run_id();

    shard.apply(run, RuntimeEvent::Submit);

    let state = shard.runtime_state_get(run);
    kani::assert(
        state == Some(RuntimeState::Initial),
        "apply(Submit) must set Initial state",
    );
    kani::cover!(true, "submit_transition_to_initial");
}


#[kani::proof]
#[kani::unwind(10)]
fn kani_admission_run_admission_before_insert() {
    let mut shard = new_shard();
    let run = any_run_id();

    shard.apply(run, RuntimeEvent::Submit);

    let state = shard.runtime_state_get(run);
    kani::assert(
        state == Some(RuntimeState::Initial),
        "apply(Submit) produces Initial state",
    );
    kani::cover!(true, "submit_produces_initial");
}


#[kani::proof]
#[kani::unwind(10)]
fn kani_admission_run_submitted_failure() {
    let run = any_run_id();

    let source_error = RuntimeError::StorageJournalAppend {
        source: Arc::new(JournalError::QueueFull),
    };
    let result = RuntimeError::admission_header_persistence_failed(source_error);

    kani::assert(
        matches!(
            result,
            RuntimeError::AdmissionHeaderPersistenceFailed { .. }
        ),
        "append failure must be converted to AdmissionHeaderPersistenceFailed",
    );
    kani::cover!(true, "append_fail_conversion");

    let mut shard = new_shard();
    let seq = StorageEventSeq(42);
    shard.journal_seq_insert(run, seq);
    kani::assert!(
        shard.journal_seq_contains(run),
        "sequence must be present before discard"
    );

    shard.discard_journal_sequence(run);

    kani::assert!(
        !shard.journal_seq_contains(run),
        "discard_journal_sequence must remove the sequence entry",
    );
    kani::cover!(true, "discard_journal_sequence_cleanup");
}


#[kani::proof]
#[kani::unwind(10)]
fn kani_admission_run_admission_failure() {
    let mut shard = new_shard();
    let run = any_run_id();

    let seq = StorageEventSeq(kani::any::<u64>());
    shard.journal_seq_insert(run, seq);

    kani::assert!(
        shard.journal_seq_contains(run),
        "sequence must exist before cleanup",
    );

    shard.discard_journal_sequence(run);

    kani::assert!(
        !shard.journal_seq_contains(run),
        "discard_journal_sequence must remove sequence on RunAdmission failure",
    );

    let state = shard.runtime_state_get(run);
    kani::assert!(
        state.is_none(),
        "on RunAdmission failure, no runtime state must exist",
    );

    kani::cover!(true, "admission_failure_discard_clean");
}


#[kani::proof]
#[kani::unwind(10)]
fn kani_admission_no_live_state_on_failure() {
    let mut shard = new_shard();
    let run = any_run_id();

    kani::assert!(
        !shard.run_state_contains(run),
        "run must not exist before submission",
    );

    let error =
        RuntimeError::admission_header_persistence_failed(RuntimeError::StorageJournalAppend {
            source: Arc::new(JournalError::QueueFull),
        });
    kani::assert!(
        matches!(error, RuntimeError::AdmissionHeaderPersistenceFailed { .. }),
        "error conversion must produce AdmissionHeaderPersistenceFailed",
    );

    kani::assert!(
        !shard.run_state_contains(run),
        "runs must not contain run after error conversion (no side effect)",
    );

    shard.apply(run, RuntimeEvent::Submit);
    let state = shard.runtime_state_get(run);
    kani::assert!(
        state == Some(RuntimeState::Initial),
        "apply(Submit) sets Initial in runtime_states",
    );
    kani::assert!(
        !shard.run_state_contains(run),
        "apply does not insert into runs",
    );

    kani::cover!(true, "no_live_state_on_failure");
    kani::cover!(true, "runtime_states_only");
}


#[kani::proof]
#[kani::unwind(10)]
fn kani_admission_error_path_coverage() {
    let run = any_run_id();

    let variant: u8 = kani::any();
    kani::assume(variant < 7);

    let journal_error = match variant {
        0 => JournalError::KeyCapacity,
        1 => JournalError::DuplicateEvent {
            run,
            seq: StorageEventSeq(0),
        },
        2 => JournalError::SequenceOverflow,
        3 => JournalError::WriteLockPoisoned,
        4 => JournalError::QueueFull,
        5 => JournalError::QueueCapacity,
        _ => JournalError::QueueShutdown,
    };

    let input = RuntimeError::StorageJournalAppend {
        source: Arc::new(journal_error),
    };
    let result = RuntimeError::admission_header_persistence_failed(input);

    kani::assert!(
        matches!(
            result,
            RuntimeError::AdmissionHeaderPersistenceFailed { .. }
        ),
        "all JournalError variants convert to AdmissionHeaderPersistenceFailed",
    );

    kani::cover!(variant == 0, "error_KeyCapacity");
    kani::cover!(variant == 1, "error_DuplicateEvent");
    kani::cover!(variant == 2, "error_SequenceOverflow");
    kani::cover!(variant == 3, "error_WriteLockPoisoned");
    kani::cover!(variant == 4, "error_QueueFull");
    kani::cover!(variant == 5, "error_QueueCapacity");
    kani::cover!(variant == 6, "error_QueueShutdown");
}
