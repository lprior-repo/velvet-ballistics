use super::*;
use crate::test_harness::{iterator_state_in_slot, list_in_slot};
use vb_core::value::{ConstValue, SlotValue};
use vb_core::value_store::ValueStore;
use vb_core::workflow::{
    CompiledNodeKind, CompiledWorkflow, ResourceContract, WorkflowParts, node,
};

fn fresh_frame() -> Result<RunFrame, proptest::test_runner::TestCaseError> {
    crate::test_harness::fresh_frame(4, 8)
}

fn minimal_workflow_with_constant(
    cv: ConstValue,
) -> Result<CompiledWorkflow, proptest::test_runner::TestCaseError> {
    let parts = WorkflowParts {
        semantic_source_identity: None,
        source_metadata: None,
        name: Box::from("reduce_test"),
        digest: vb_core::ids::WorkflowDigest::from_bytes([5; 32]),
        nodes: vec![node(
            StepIdx::ZERO,
            CompiledNodeKind::Finish {
                result: SlotIdx::new(0),
            },
            None,
            None,
        )]
        .into_boxed_slice(),
        expressions: Box::new([]),
        accessors: Box::new([]),
        constants: vec![cv].into_boxed_slice(),
        slot_count: 8,
        symbols_count: 0,
        entry: StepIdx::ZERO,
        step_names: Box::from([]),
        resource_contract: ResourceContract::DEFAULT,
        input_slots: Box::from([vb_core::CompiledInputSlot {
            slot: SlotIdx::new(0),
            kind: vb_core::InputSlotKind::Any,
            constraint: vb_core::CompiledInputConstraint::required(),
        }]),
    };
    Ok(CompiledWorkflow::try_from_parts(parts)?)
}

#[test]
fn reduce_start_writes_initial_accumulator() -> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let mut store = ValueStore::new();
    let plan = minimal_workflow_with_constant(ConstValue::I64(100))?;
    let input = SlotIdx::new(0);
    let accumulator = SlotIdx::new(1);
    let output = SlotIdx::new(2);
    let initial = ConstIdx::new(0);
    let body = StepIdx::new(1);
    let done = StepIdx::new(2);
    list_in_slot(
        &mut run,
        &mut store,
        input,
        vec![SlotValue::I64(1), SlotValue::I64(2)],
    )?;

    let result = reduce_start(
        &plan,
        &mut run,
        &mut store,
        input,
        accumulator,
        initial,
        65_535,
        body,
        done,
        Some(output),
    );

    proptest::prop_assert_eq!(result, Ok(vb_core::EngineSignal::Continue));
    proptest::prop_assert_eq!(run.pc(), body);
    proptest::prop_assert_eq!(*run.read_slot(accumulator)?, SlotValue::I64(100));
    Ok(())
}

#[test]
fn reduce_next_applies_item_to_accumulator() -> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let mut store = ValueStore::new();
    let iterator_slot = SlotIdx::new(0);
    let accumulator = SlotIdx::new(1);
    let output = SlotIdx::new(2);
    let body = StepIdx::new(1);
    let done = StepIdx::new(2);
    iterator_state_in_slot(
        &mut run,
        &mut store,
        iterator_slot,
        vec![SlotValue::I64(5), SlotValue::I64(6)],
        0,
    )?;

    let result = reduce_next(
        &mut run,
        &mut store,
        iterator_slot,
        accumulator,
        body,
        done,
        Some(output),
    );

    proptest::prop_assert_eq!(result, Ok(vb_core::EngineSignal::Continue));
    proptest::prop_assert_eq!(run.pc(), body);
    proptest::prop_assert_eq!(*run.read_slot(output)?, SlotValue::I64(5));
    Ok(())
}

#[test]
fn reduce_finish_writes_final_accumulator_to_output() -> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let accumulator = SlotIdx::new(0);
    let output = SlotIdx::new(1);
    let next_step = StepIdx::new(3);
    run.write_slot(accumulator, SlotValue::I64(42))?;

    let result = reduce_finish(
        &mut run,
        accumulator,
        Some(output),
        Some(next_step),
        StepIdx::ZERO,
    );

    proptest::prop_assert_eq!(result, Ok(vb_core::EngineSignal::Continue));
    proptest::prop_assert_eq!(run.pc(), next_step);
    proptest::prop_assert_eq!(*run.read_slot(output)?, SlotValue::I64(42));
    Ok(())
}

#[test]
fn reduce_start_returns_error_when_input_is_not_list() -> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let mut store = ValueStore::new();
    let plan = minimal_workflow_with_constant(ConstValue::I64(0))?;
    run.write_slot(SlotIdx::new(0), SlotValue::Bool(true))?;
    let result = reduce_start(
        &plan,
        &mut run,
        &mut store,
        SlotIdx::new(0),
        SlotIdx::new(1),
        ConstIdx::new(0),
        65_535,
        StepIdx::new(1),
        StepIdx::new(2),
        Some(SlotIdx::new(2)),
    );
    match result {
        Err(EngineError::TypeMismatch { expected, found }) => {
            proptest::prop_assert_eq!(expected, "list");
            proptest::prop_assert_eq!(found, "boolean");
        }
        other => {
            proptest::prop_assert_eq!(other, Ok(vb_core::EngineSignal::Continue));
        }
    }
    Ok(())
}

#[test]
fn reduce_start_returns_error_when_output_missing() -> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let mut store = ValueStore::new();
    let plan = minimal_workflow_with_constant(ConstValue::I64(0))?;
    list_in_slot(
        &mut run,
        &mut store,
        SlotIdx::new(0),
        vec![SlotValue::I64(1)],
    )?;
    let result = reduce_start(
        &plan,
        &mut run,
        &mut store,
        SlotIdx::new(0),
        SlotIdx::new(1),
        ConstIdx::new(0),
        65_535,
        StepIdx::new(1),
        StepIdx::new(2),
        None,
    );
    match result {
        Err(EngineError::MissingOutputSlot { step }) => {
            proptest::prop_assert_eq!(step, StepIdx::ZERO);
        }
        other => {
            proptest::prop_assert_eq!(other, Ok(vb_core::EngineSignal::Continue));
        }
    }
    Ok(())
}

#[test]
fn reduce_start_jumps_to_done_when_list_empty() -> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let mut store = ValueStore::new();
    let plan = minimal_workflow_with_constant(ConstValue::I64(100))?;
    let done = StepIdx::new(3);
    list_in_slot(&mut run, &mut store, SlotIdx::new(0), vec![])?;
    let result = reduce_start(
        &plan,
        &mut run,
        &mut store,
        SlotIdx::new(0),
        SlotIdx::new(1),
        ConstIdx::new(0),
        65_535,
        StepIdx::new(1),
        done,
        Some(SlotIdx::new(2)),
    );
    proptest::prop_assert_eq!(result, Ok(vb_core::EngineSignal::Continue));
    proptest::prop_assert_eq!(run.pc(), done);
    Ok(())
}

#[test]
fn reduce_start_returns_error_when_constant_missing() -> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let mut store = ValueStore::new();
    let plan = minimal_workflow_with_constant(ConstValue::I64(0))?;
    list_in_slot(
        &mut run,
        &mut store,
        SlotIdx::new(0),
        vec![SlotValue::I64(1)],
    )?;
    let result = reduce_start(
        &plan,
        &mut run,
        &mut store,
        SlotIdx::new(0),
        SlotIdx::new(1),
        ConstIdx::new(99),
        65_535,
        StepIdx::new(1),
        StepIdx::new(2),
        Some(SlotIdx::new(2)),
    );
    match result {
        Err(EngineError::ConstOutOfBounds { index }) => {
            proptest::prop_assert_eq!(index, ConstIdx::new(99));
        }
        other => {
            proptest::prop_assert_eq!(other, Ok(vb_core::EngineSignal::Continue));
        }
    }
    Ok(())
}

#[test]
fn reduce_next_binds_first_remaining_item() -> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let mut store = ValueStore::new();
    let iterator_slot = SlotIdx::new(0);
    let output = SlotIdx::new(2);
    let body = StepIdx::new(1);
    iterator_state_in_slot(
        &mut run,
        &mut store,
        iterator_slot,
        vec![SlotValue::I64(42), SlotValue::I64(99)],
        0,
    )?;
    let result = reduce_next(
        &mut run,
        &mut store,
        iterator_slot,
        SlotIdx::new(1),
        body,
        StepIdx::new(2),
        Some(output),
    );
    proptest::prop_assert_eq!(result, Ok(vb_core::EngineSignal::Continue));
    proptest::prop_assert_eq!(*run.read_slot(output)?, SlotValue::I64(42));
    Ok(())
}

#[test]
fn reduce_next_rejects_empty_iterator_state() -> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let mut store = ValueStore::new();
    let iterator_slot = SlotIdx::new(0);
    let done = StepIdx::new(3);
    list_in_slot(&mut run, &mut store, iterator_slot, vec![])?;
    let before = run.pc();
    let result = reduce_next(
        &mut run,
        &mut store,
        iterator_slot,
        SlotIdx::new(1),
        StepIdx::new(1),
        done,
        Some(SlotIdx::new(2)),
    );
    proptest::prop_assert_eq!(
        result,
        Err(EngineError::InternalInvariantViolation {
            reason: "iterator state must be a 2-element list".into()
        })
    );
    proptest::prop_assert_eq!(run.pc(), before);
    Ok(())
}

#[test]
fn reduce_finish_returns_error_when_output_missing() -> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    run.write_slot(SlotIdx::new(0), SlotValue::I64(42))?;
    let result = reduce_finish(
        &mut run,
        SlotIdx::new(0),
        None,
        Some(StepIdx::new(1)),
        StepIdx::ZERO,
    );
    match result {
        Err(EngineError::MissingOutputSlot { step }) => {
            proptest::prop_assert_eq!(step, StepIdx::ZERO);
        }
        other => {
            proptest::prop_assert_eq!(other, Ok(vb_core::EngineSignal::Continue));
        }
    }
    Ok(())
}

#[test]
fn reduce_finish_returns_error_when_next_missing() -> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    run.write_slot(SlotIdx::new(0), SlotValue::I64(42))?;
    let result = reduce_finish(
        &mut run,
        SlotIdx::new(0),
        Some(SlotIdx::new(1)),
        None,
        StepIdx::ZERO,
    );
    match result {
        Err(EngineError::MissingNextStep { step }) => {
            proptest::prop_assert_eq!(step, StepIdx::ZERO);
        }
        other => {
            proptest::prop_assert_eq!(other, Ok(vb_core::EngineSignal::Continue));
        }
    }
    Ok(())
}

#[test]
fn reduce_start_writes_initial_accumulator_from_constant() -> proptest::test_runner::TestCaseResult
{
    let mut run = fresh_frame()?;
    let mut store = ValueStore::new();
    let plan = minimal_workflow_with_constant(ConstValue::I64(100))?;
    let accumulator = SlotIdx::new(1);
    list_in_slot(
        &mut run,
        &mut store,
        SlotIdx::new(0),
        vec![SlotValue::I64(1), SlotValue::I64(2)],
    )?;
    let result = reduce_start(
        &plan,
        &mut run,
        &mut store,
        SlotIdx::new(0),
        accumulator,
        ConstIdx::new(0),
        65_535,
        StepIdx::new(1),
        StepIdx::new(2),
        Some(SlotIdx::new(2)),
    );
    proptest::prop_assert_eq!(result, Ok(vb_core::EngineSignal::Continue));
    proptest::prop_assert_eq!(*run.read_slot(accumulator)?, SlotValue::I64(100));
    Ok(())
}

#[test]
fn reduce_next_returns_error_when_output_missing() -> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let mut store = ValueStore::new();
    let iterator_slot = SlotIdx::new(0);
    iterator_state_in_slot(
        &mut run,
        &mut store,
        iterator_slot,
        vec![SlotValue::I64(1)],
        0,
    )?;
    let result = reduce_next(
        &mut run,
        &mut store,
        iterator_slot,
        SlotIdx::new(1),
        StepIdx::new(1),
        StepIdx::new(2),
        None,
    );
    match result {
        Err(EngineError::MissingOutputSlot { step }) => {
            proptest::prop_assert_eq!(step, StepIdx::ZERO);
        }
        other => {
            proptest::prop_assert_eq!(other, Ok(vb_core::EngineSignal::Continue));
        }
    }
    Ok(())
}

#[test]
fn reduce_start_increments_executed_counter() -> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let mut store = ValueStore::new();
    let plan = minimal_workflow_with_constant(ConstValue::I64(0))?;
    list_in_slot(
        &mut run,
        &mut store,
        SlotIdx::new(0),
        vec![SlotValue::I64(1)],
    )?;
    let before = run.executed();
    let result = reduce_start(
        &plan,
        &mut run,
        &mut store,
        SlotIdx::new(0),
        SlotIdx::new(1),
        ConstIdx::new(0),
        65_535,
        StepIdx::new(1),
        StepIdx::new(2),
        Some(SlotIdx::new(2)),
    );
    proptest::prop_assert_eq!(result, Ok(vb_core::EngineSignal::Continue));
    proptest::prop_assert_eq!(run.executed(), before + 1);
    Ok(())
}

#[test]
fn reduce_next_increments_executed_counter() -> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let mut store = ValueStore::new();
    let iterator_slot = SlotIdx::new(0);
    iterator_state_in_slot(
        &mut run,
        &mut store,
        iterator_slot,
        vec![SlotValue::I64(1)],
        0,
    )?;
    let before = run.executed();
    let result = reduce_next(
        &mut run,
        &mut store,
        iterator_slot,
        SlotIdx::new(1),
        StepIdx::new(1),
        StepIdx::new(2),
        Some(SlotIdx::new(2)),
    );
    proptest::prop_assert_eq!(result, Ok(vb_core::EngineSignal::Continue));
    proptest::prop_assert_eq!(run.executed(), before + 1);
    Ok(())
}

#[test]
fn reduce_finish_increments_executed_counter() -> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    run.write_slot(SlotIdx::new(0), SlotValue::I64(42))?;
    let before = run.executed();
    let result = reduce_finish(
        &mut run,
        SlotIdx::new(0),
        Some(SlotIdx::new(1)),
        Some(StepIdx::new(3)),
        StepIdx::ZERO,
    );
    proptest::prop_assert_eq!(result, Ok(vb_core::EngineSignal::Continue));
    proptest::prop_assert_eq!(run.executed(), before + 1);
    Ok(())
}

#[test]
fn reduce_next_returns_error_when_not_list() -> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let mut store = ValueStore::new();
    let iterator_slot = SlotIdx::new(0);
    run.write_slot(iterator_slot, SlotValue::Bool(true))?;
    let result = reduce_next(
        &mut run,
        &mut store,
        iterator_slot,
        SlotIdx::new(1),
        StepIdx::new(1),
        StepIdx::new(2),
        Some(SlotIdx::new(2)),
    );
    match result {
        Err(EngineError::TypeMismatch { expected, found }) => {
            proptest::prop_assert_eq!(expected, "list");
            proptest::prop_assert_eq!(found, "boolean");
        }
        other => {
            proptest::prop_assert_eq!(other, Ok(vb_core::EngineSignal::Continue));
        }
    }
    Ok(())
}

#[test]
fn reduce_start_writes_cursor_state_to_iterator_slot() -> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let mut store = ValueStore::new();
    let plan = minimal_workflow_with_constant(ConstValue::I64(0))?;
    let output = SlotIdx::new(2);
    list_in_slot(
        &mut run,
        &mut store,
        SlotIdx::new(0),
        vec![SlotValue::I64(10), SlotValue::I64(20), SlotValue::I64(30)],
    )?;
    let result = reduce_start(
        &plan,
        &mut run,
        &mut store,
        SlotIdx::new(0),
        SlotIdx::new(1),
        ConstIdx::new(0),
        65_535,
        StepIdx::new(1),
        StepIdx::new(2),
        Some(output),
    );
    proptest::prop_assert_eq!(result, Ok(vb_core::EngineSignal::Continue));
    match *run.read_slot(output)? {
        SlotValue::List(state_id) => {
            let state = store.list(state_id)?;
            proptest::prop_assert_eq!(state.len(), 2, "cursor state must be 2 elements");
            proptest::prop_assert_eq!(state.get(1).copied(), Some(SlotValue::I64(1)));
        }
        other => {
            proptest::prop_assert_eq!(other, SlotValue::I64(0));
        }
    }
    Ok(())
}

#[test]
fn reduce_next_writes_cursor_state_to_iterator_slot() -> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let mut store = ValueStore::new();
    let iterator_slot = SlotIdx::new(0);
    let output = SlotIdx::new(2);
    iterator_state_in_slot(
        &mut run,
        &mut store,
        iterator_slot,
        vec![SlotValue::I64(1), SlotValue::I64(2), SlotValue::I64(3)],
        0,
    )?;
    let result = reduce_next(
        &mut run,
        &mut store,
        iterator_slot,
        SlotIdx::new(1),
        StepIdx::new(1),
        StepIdx::new(2),
        Some(output),
    );
    proptest::prop_assert_eq!(result, Ok(vb_core::EngineSignal::Continue));
    match *run.read_slot(iterator_slot)? {
        SlotValue::List(state_id) => {
            let state = store.list(state_id)?;
            proptest::prop_assert_eq!(state.len(), 2, "cursor state must be 2 elements");
            proptest::prop_assert_eq!(state.get(1).copied(), Some(SlotValue::I64(1)));
        }
        other => {
            proptest::prop_assert_eq!(other, SlotValue::I64(0));
        }
    }
    Ok(())
}

#[test]
fn reduce_start_empty_list_with_initial_value_jumps_to_done()
-> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let mut store = ValueStore::new();
    let plan = minimal_workflow_with_constant(ConstValue::I64(100))?;
    let accumulator = SlotIdx::new(1);
    let done = StepIdx::new(3);
    list_in_slot(&mut run, &mut store, SlotIdx::new(0), vec![])?;
    let result = reduce_start(
        &plan,
        &mut run,
        &mut store,
        SlotIdx::new(0),
        accumulator,
        ConstIdx::new(0),
        65_535,
        StepIdx::new(1),
        done,
        Some(SlotIdx::new(2)),
    );
    proptest::prop_assert_eq!(result, Ok(vb_core::EngineSignal::Continue));
    proptest::prop_assert_eq!(run.pc(), done);
    proptest::prop_assert_eq!(*run.read_slot(accumulator)?, SlotValue::I64(100));
    Ok(())
}

#[test]
fn reduce_start_single_item_list_writes_cursor_state_and_jumps_to_body()
-> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let mut store = ValueStore::new();
    let plan = minimal_workflow_with_constant(ConstValue::I64(0))?;
    let body = StepIdx::new(1);
    let output = SlotIdx::new(2);
    list_in_slot(
        &mut run,
        &mut store,
        SlotIdx::new(0),
        vec![SlotValue::I64(42)],
    )?;
    let result = reduce_start(
        &plan,
        &mut run,
        &mut store,
        SlotIdx::new(0),
        SlotIdx::new(1),
        ConstIdx::new(0),
        65_535,
        body,
        StepIdx::new(2),
        Some(output),
    );
    proptest::prop_assert_eq!(result, Ok(vb_core::EngineSignal::Continue));
    proptest::prop_assert_eq!(run.pc(), body);
    match *run.read_slot(output)? {
        SlotValue::List(state_id) => {
            let state = store.list(state_id)?;
            proptest::prop_assert_eq!(state.len(), 2, "cursor state must be 2 elements");
            proptest::prop_assert_eq!(state.get(1).copied(), Some(SlotValue::I64(1)));
        }
        other => {
            proptest::prop_assert_eq!(other, SlotValue::I64(0));
        }
    }
    Ok(())
}

#[test]
fn reduce_start_first_item_in_input_cursor_state_in_output() -> proptest::test_runner::TestCaseResult
{
    let mut run = fresh_frame()?;
    let mut store = ValueStore::new();
    let plan = minimal_workflow_with_constant(ConstValue::I64(0))?;
    let input = SlotIdx::new(0);
    let output = SlotIdx::new(2);
    list_in_slot(
        &mut run,
        &mut store,
        input,
        vec![SlotValue::I64(10), SlotValue::I64(20)],
    )?;
    let result = reduce_start(
        &plan,
        &mut run,
        &mut store,
        input,
        SlotIdx::new(1),
        ConstIdx::new(0),
        65_535,
        StepIdx::new(1),
        StepIdx::new(2),
        Some(output),
    );
    proptest::prop_assert_eq!(result, Ok(vb_core::EngineSignal::Continue));
    proptest::prop_assert_eq!(*run.read_slot(input)?, SlotValue::I64(10));
    match *run.read_slot(output)? {
        SlotValue::List(state_id) => {
            let state = store.list(state_id)?;
            proptest::prop_assert_eq!(state.len(), 2, "cursor state must be 2 elements");
            proptest::prop_assert_eq!(state.get(1).copied(), Some(SlotValue::I64(1)));
        }
        other => {
            proptest::prop_assert_eq!(other, SlotValue::I64(0));
        }
    }
    Ok(())
}

#[test]
fn reduce_start_null_initial_constant_succeeds() -> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let mut store = ValueStore::new();
    let plan = minimal_workflow_with_constant(ConstValue::Null)?;
    let accumulator = SlotIdx::new(1);
    list_in_slot(
        &mut run,
        &mut store,
        SlotIdx::new(0),
        vec![SlotValue::I64(1)],
    )?;
    let result = reduce_start(
        &plan,
        &mut run,
        &mut store,
        SlotIdx::new(0),
        accumulator,
        ConstIdx::new(0),
        65_535,
        StepIdx::new(1),
        StepIdx::new(2),
        Some(SlotIdx::new(2)),
    );
    proptest::prop_assert_eq!(result, Ok(vb_core::EngineSignal::Continue));
    proptest::prop_assert_eq!(*run.read_slot(accumulator)?, SlotValue::Null);
    Ok(())
}

#[test]
fn reduce_start_bool_initial_constant_succeeds() -> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let mut store = ValueStore::new();
    let plan = minimal_workflow_with_constant(ConstValue::Bool(true))?;
    let accumulator = SlotIdx::new(1);
    list_in_slot(
        &mut run,
        &mut store,
        SlotIdx::new(0),
        vec![SlotValue::I64(1)],
    )?;
    let result = reduce_start(
        &plan,
        &mut run,
        &mut store,
        SlotIdx::new(0),
        accumulator,
        ConstIdx::new(0),
        65_535,
        StepIdx::new(1),
        StepIdx::new(2),
        Some(SlotIdx::new(2)),
    );
    proptest::prop_assert_eq!(result, Ok(vb_core::EngineSignal::Continue));
    proptest::prop_assert_eq!(*run.read_slot(accumulator)?, SlotValue::Bool(true));
    Ok(())
}

#[test]
fn reduce_next_single_remaining_item_produces_exhausted_cursor()
-> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let mut store = ValueStore::new();
    let iterator_slot = SlotIdx::new(0);
    let output = SlotIdx::new(2);
    iterator_state_in_slot(
        &mut run,
        &mut store,
        iterator_slot,
        vec![SlotValue::I64(42)],
        0,
    )?;
    let result = reduce_next(
        &mut run,
        &mut store,
        iterator_slot,
        SlotIdx::new(1),
        StepIdx::new(1),
        StepIdx::new(2),
        Some(output),
    );
    proptest::prop_assert_eq!(result, Ok(vb_core::EngineSignal::Continue));
    proptest::prop_assert_eq!(*run.read_slot(output)?, SlotValue::I64(42));
    match *run.read_slot(iterator_slot)? {
        SlotValue::List(state_id) => {
            let state = store.list(state_id)?;
            proptest::prop_assert_eq!(state.len(), 2, "cursor state must be 2 elements");
            proptest::prop_assert_eq!(state.get(1).copied(), Some(SlotValue::I64(1)));
        }
        other => {
            proptest::prop_assert_eq!(other, SlotValue::I64(0));
        }
    }
    Ok(())
}

#[test]
fn reduce_finish_copies_accumulator_to_output_verbatim() -> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let accumulator = SlotIdx::new(0);
    let output = SlotIdx::new(1);
    let next_step = StepIdx::new(3);
    run.write_slot(accumulator, SlotValue::Bool(false))?;
    let result = reduce_finish(
        &mut run,
        accumulator,
        Some(output),
        Some(next_step),
        StepIdx::ZERO,
    );
    proptest::prop_assert_eq!(result, Ok(vb_core::EngineSignal::Continue));
    proptest::prop_assert_eq!(*run.read_slot(output)?, SlotValue::Bool(false));
    Ok(())
}

#[test]
fn reduce_finish_missing_next_does_not_mutate_output() -> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let acc = SlotIdx::new(0);
    let output = SlotIdx::new(1);
    run.write_slot(acc, SlotValue::I64(42))
        .map_err(|e| proptest::test_runner::TestCaseError::fail(format!("{e:?}")))?;

    let result = reduce_finish(&mut run, acc, Some(output), None, StepIdx::ZERO);
    proptest::prop_assert_eq!(
        result,
        Err(EngineError::MissingNextStep {
            step: StepIdx::ZERO
        })
    );
    proptest::prop_assert_eq!(
        run.read_slot(output),
        Err(EngineError::SlotUninitialized { slot: output })
    );
    Ok(())
}

proptest::proptest! {
    #[test]
    fn reduce_state_and_cursor_bounds(source: u32, position: u32, arbitrary: usize) {
        let slot = SlotIdx::new(0);
        let mut frame = fresh_frame()?;
        let mut store = ValueStore::new();
        list_in_slot(&mut frame, &mut store, slot, vec![SlotValue::I64(i64::from(source)), SlotValue::I64(i64::from(position))])?;
        let seed = decode_reduce_advance_state(&frame, &store, slot)?;
        proptest::prop_assert_eq!((seed.source_id.get(), seed.cursor, seed.iterator_slot), (source, usize::try_from(position)?, slot));
        for index in [arbitrary, usize::MAX, 0] {
            proptest::prop_assert_eq!(advance_cursor(index).ok(), usize::try_from(index as u128 + 1).ok());
        }
    }
}
