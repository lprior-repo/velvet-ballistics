#![cfg(kani)]
#![forbid(unsafe_code)]

use crate::{
    codec::validation::{is_known_record_kind, unknown_record_kind_value},
    constants::{PREFIX_INDEX_ACTION, PREFIX_INDEX_WORKFLOW, PREFIX_RUN_EVENT, PREFIX_RUN_HEADER},
    keys,
    records::RecordKind,
    types::EventSeq,
};
use core::mem::ManuallyDrop;
use vb_core::{ActionId, RunId, SeqNo, StepIdx, WorkflowId};

#[derive(Clone, Copy, kani::Arbitrary)]
struct SymbolicKeyInputs {
    run: u64,
    seq: u64,
    workflow_raw: u32,
    action_raw: u16,
    step_raw: u16,
}

#[derive(Clone, Copy, kani::Arbitrary)]
struct SymbolicRecordKindInput {
    record_kind_raw: u16,
}

fn unknown_record_kind(kind: u16) -> bool {
    !matches!(kind, 1..=4 | 10..=51 | 54..=57)
}

fn assert_key_contracts(inputs: SymbolicKeyInputs) {
    let run_value = inputs.run;
    let seq_value = inputs.seq;
    let workflow_value = inputs.workflow_raw;
    let action_value = inputs.action_raw;
    let step_value = inputs.step_raw;

    let run = RunId::new(run_value);
    let seq = EventSeq::new(seq_value);
    let workflow = WorkflowId::new(workflow_value);
    let action = ActionId::new(action_value);
    let step = StepIdx::new(step_value);

    // The only outcomes are fixed byte arrays, InvalidRunId, SequenceOverflow
    // and KeyCapacity. Inspect these without pulling in recursive destructor
    // paths for the other variants of JournalError.
    match SeqNo::new(seq_value).checked_add(1) {
        Some(next) => assert!(seq_value.checked_add(1) == Some(next.get())),
        None => assert!(seq_value == u64::MAX),
    }
    // Select an arbitrary builder, independently of its inputs. All four
    // must refuse zero, even when the sequence is also the sentinel.
    let builder = kani::any::<u8>() % 4;
    if builder == 0 {
        match *ManuallyDrop::new(keys::run_header_key(run)) {
            Ok(key) => {
                assert_ne!(run_value, 0);
                assert!(key[0] == PREFIX_RUN_HEADER);
                let i = kani::any::<usize>() % 8;
                assert!(key[1 + i] == run_value.to_be_bytes()[i]);
            }
            Err(crate::JournalError::InvalidRunId { run: invalid }) => {
                assert_eq!(run_value, 0);
                assert_eq!(invalid, run);
            }
            Err(_) => panic!("unexpected key error"),
        }
    }
    if builder == 1 {
        match *ManuallyDrop::new(keys::run_event_key(run, seq)) {
            Ok(key) => {
                assert_ne!(run_value, 0);
                assert_ne!(seq_value, u64::MAX);
                assert!(key[0] == PREFIX_RUN_EVENT);
                let i = kani::any::<usize>() % 8;
                assert!(key[1 + i] == run_value.to_be_bytes()[i]);
                let i = kani::any::<usize>() % 8;
                assert!(key[9 + i] == seq_value.to_be_bytes()[i]);
            }
            Err(crate::JournalError::SequenceOverflow) => {
                assert_ne!(run_value, 0);
                assert_eq!(seq_value, u64::MAX);
            }
            Err(crate::JournalError::InvalidRunId { run: invalid }) => {
                assert_eq!(run_value, 0);
                assert_eq!(invalid, run);
            }
            Err(_) => panic!("unexpected key error"),
        }
    }
    if builder == 2 {
        match *ManuallyDrop::new(keys::index_workflow_key(workflow, run)) {
            Ok(key) => {
                assert_ne!(run_value, 0);
                assert!(key[0] == PREFIX_INDEX_WORKFLOW);
                let i = kani::any::<usize>() % 4;
                assert!(key[1 + i] == workflow_value.to_be_bytes()[i]);
                let i = kani::any::<usize>() % 8;
                assert!(key[5 + i] == run_value.to_be_bytes()[i]);
            }
            Err(crate::JournalError::InvalidRunId { run: invalid }) => {
                assert_eq!(run_value, 0);
                assert_eq!(invalid, run);
            }
            Err(_) => panic!("unexpected key error"),
        }
    }
    if builder == 3 {
        match *ManuallyDrop::new(keys::index_action_key(action, run, step)) {
            Ok(key) => {
                assert_ne!(run_value, 0);
                assert!(key[0] == PREFIX_INDEX_ACTION);
                let i = kani::any::<usize>() % 2;
                assert!(key[1 + i] == action_value.to_be_bytes()[i]);
                let i = kani::any::<usize>() % 8;
                assert!(key[3 + i] == run_value.to_be_bytes()[i]);
                let i = kani::any::<usize>() % 2;
                assert!(key[11 + i] == step_value.to_be_bytes()[i]);
            }
            Err(crate::JournalError::InvalidRunId { run: invalid }) => {
                assert_eq!(run_value, 0);
                assert_eq!(invalid, run);
            }
            Err(_) => panic!("unexpected key error"),
        }
    }
}

// Each arbitrary offset proves all positions of its big-endian field.
// The only errors here are flat. ArrayVec writes use no element loop.
#[kani::proof]
#[kani::unwind(2)]
fn vb_eepg_typed_partitioned_ids() {
    let inputs: SymbolicKeyInputs = kani::any();
    assert_key_contracts(inputs);
}

// A zero run fails before key assembly or any byte comparison.
#[kani::proof]
#[kani::unwind(1)]
fn vb_eepg_typed_partitioned_ids_zero_run_rejection() {
    let mut inputs: SymbolicKeyInputs = kani::any();
    inputs.run = 0;
    assert_key_contracts(inputs);
}

fn assert_record_kind_contract(input: SymbolicRecordKindInput) {
    let kind = input.record_kind_raw;
    assert!(is_known_record_kind(kind) != unknown_record_kind(kind));
    if unknown_record_kind(kind) {
        assert!(unknown_record_kind_value(kind) == Some(kind));
    }
    assert!(RecordKind::WorkflowSource.id() == 1);
    assert!(RecordKind::CompiledIr.id() == 2);
    assert!(RecordKind::RunHeader.id() == 3);
    assert!(RecordKind::RunAccepted.id() == 10);
    assert!(RecordKind::RunAnswered.id() == 27);
    assert!(RecordKind::Snapshot.id() == 30);
    assert!(RecordKind::Blob.id() == 40);
    assert!(RecordKind::IndexUpdate.id() == 50);
}

#[kani::proof]
fn vb_eepg_record_kind_contracts() {
    let input: SymbolicRecordKindInput = kani::any();
    assert_record_kind_contract(input);
}

#[kani::proof]
fn vb_eepg_unknown_record_kind_error_contract() {
    let input: SymbolicRecordKindInput = kani::any();
    let kind = input.record_kind_raw;
    let result = unknown_record_kind_value(kind);
    if unknown_record_kind(kind) {
        assert_eq!(result, Some(kind));
    } else {
        assert!(result.is_none());
    }
}

fn assert_key_offsets(inputs: SymbolicKeyInputs) {
    let run_value = inputs.run;
    let seq_value = inputs.seq;
    let workflow_value = inputs.workflow_raw;
    let action_value = inputs.action_raw;
    let step_value = inputs.step_raw;

    let run = RunId::new(run_value);
    let seq = EventSeq::new(seq_value);
    let workflow = WorkflowId::new(workflow_value);
    let action = ActionId::new(action_value);
    let step = StepIdx::new(step_value);

    // The only outcomes are fixed byte arrays, InvalidRunId, SequenceOverflow
    // and KeyCapacity. Inspect these without pulling in recursive destructor
    // paths for the other variants of JournalError.
    match SeqNo::new(seq_value).checked_add(1) {
        Some(next) => assert!(seq_value.checked_add(1) == Some(next.get())),
        None => assert!(seq_value == u64::MAX),
    }
    // Select an arbitrary builder, independently of its inputs. All four
    // must refuse zero, even when the sequence is also the sentinel.
    let builder = kani::any::<u8>() % 4;
    if builder == 0 {
        match *ManuallyDrop::new(keys::run_header_key(run)) {
            Ok(key) => {
                assert_ne!(run_value, 0);
                assert!(key[0] == PREFIX_RUN_HEADER);
                let i = kani::any::<usize>() % 8;
                assert!(key[1 + i] == run_value.to_be_bytes()[i]);
            }
            Err(crate::JournalError::InvalidRunId { run: invalid }) => {
                assert_eq!(run_value, 0);
                assert_eq!(invalid, run);
            }
            Err(_) => panic!("unexpected key error"),
        }
    }
    if builder == 1 {
        match *ManuallyDrop::new(keys::run_event_key(run, seq)) {
            Ok(key) => {
                assert_ne!(run_value, 0);
                assert_ne!(seq_value, u64::MAX);
                assert!(key[0] == PREFIX_RUN_EVENT);
                let i = kani::any::<usize>() % 8;
                assert!(key[1 + i] == run_value.to_be_bytes()[i]);
                let i = kani::any::<usize>() % 8;
                assert!(key[9 + i] == seq_value.to_be_bytes()[i]);
            }
            Err(crate::JournalError::SequenceOverflow) => {
                assert_ne!(run_value, 0);
                assert_eq!(seq_value, u64::MAX);
            }
            Err(crate::JournalError::InvalidRunId { run: invalid }) => {
                assert_eq!(run_value, 0);
                assert_eq!(invalid, run);
            }
            Err(_) => panic!("unexpected key error"),
        }
    }
    if builder == 2 {
        match *ManuallyDrop::new(keys::index_workflow_key(workflow, run)) {
            Ok(key) => {
                assert_ne!(run_value, 0);
                assert!(key[0] == PREFIX_INDEX_WORKFLOW);
                let i = kani::any::<usize>() % 4;
                assert!(key[1 + i] == workflow_value.to_be_bytes()[i]);
                let i = kani::any::<usize>() % 8;
                assert!(key[5 + i] == run_value.to_be_bytes()[i]);
            }
            Err(crate::JournalError::InvalidRunId { run: invalid }) => {
                assert_eq!(run_value, 0);
                assert_eq!(invalid, run);
            }
            Err(_) => panic!("unexpected key error"),
        }
    }
    if builder == 3 {
        match *ManuallyDrop::new(keys::index_action_key(action, run, step)) {
            Ok(key) => {
                assert_ne!(run_value, 0);
                assert!(key[0] == PREFIX_INDEX_ACTION);
                let i = kani::any::<usize>() % 2;
                assert!(key[1 + i] == action_value.to_be_bytes()[i]);
                let i = kani::any::<usize>() % 8;
                assert!(key[3 + i] == run_value.to_be_bytes()[i]);
                let i = kani::any::<usize>() % 2;
                assert!(key[11 + i] == step_value.to_be_bytes()[i]);
            }
            Err(crate::JournalError::InvalidRunId { run: invalid }) => {
                assert_eq!(run_value, 0);
                assert_eq!(invalid, run);
            }
            Err(_) => panic!("unexpected key error"),
        }
    }
}

// Each arbitrary offset proves all positions of its big-endian field.
// The only errors here are flat. ArrayVec writes use no element loop.
#[kani::proof]
#[kani::unwind(2)]
fn vb_eepg_arbitrary_key_offsets() {
    let inputs: SymbolicKeyInputs = kani::any();
    assert_key_offsets(inputs);
}

// All four builders above call this gate before writing their key. Check its
// entire input domain without pulling ArrayVec assembly into this proof.
#[kani::proof]
#[kani::unwind(1)]
fn vb_eepg_run_gate_exact() {
    let id: u64 = kani::any();
    let result = ManuallyDrop::new(keys::require_non_zero_run(RunId::new(id)));
    if id == 0 {
        assert!(matches!(
            *result,
            Err(crate::JournalError::InvalidRunId { run }) if run.get() == id
        ));
    } else {
        assert!(result.is_ok());
    }
    kani::cover!(id == 0, "zero run refused");
    kani::cover!(id == u64::MAX, "largest run admitted");
}
