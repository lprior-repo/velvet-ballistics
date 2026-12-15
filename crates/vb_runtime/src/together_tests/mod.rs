use super::*;
use crate::test_harness::list_in_slot;
use vb_core::ids::BranchIdx;
use vb_core::value::Taint;
use vb_core::value_store::ValueStore;

fn fresh_frame() -> Result<RunFrame, proptest::test_runner::TestCaseError> {
    Ok(crate::test_harness::fresh_frame(8, 8)?)
}

fn fresh_frame_with(
    step_count: u16,
    slot_count: u16,
) -> Result<RunFrame, proptest::test_runner::TestCaseError> {
    Ok(crate::test_harness::fresh_frame(step_count, slot_count)?)
}

mod phase23;

#[test]
fn together_start_initializes_branch_tracking() -> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let mut store = ValueStore::new();
    let output = SlotIdx::new(0);
    let branch_a = StepIdx::new(1);
    let join = StepIdx::new(2);

    let result = together_start(&mut run, &mut store, &[branch_a], join, Some(output));

    proptest::prop_assert_eq!(result, Ok(vb_core::EngineSignal::Continue));
    proptest::prop_assert_eq!(run.pc(), branch_a);
    let slot_val = *run.read_slot(output)?;
    proptest::prop_assert!(matches!(slot_val, SlotValue::List(_)));
    Ok(())
}

#[test]
fn together_branch_routes_to_entry_step() -> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let mut store = ValueStore::new();
    let accumulator = SlotIdx::new(0);
    let output = SlotIdx::new(1);
    let entry = StepIdx::new(3);
    let join = StepIdx::new(4);
    list_in_slot(&mut run, &mut store, accumulator, vec![])?;

    let result = together_branch(
        &mut run,
        &mut store,
        BranchIdx::new(0),
        entry,
        join,
        accumulator,
        Some(output),
    );

    proptest::prop_assert_eq!(result, Ok(vb_core::EngineSignal::Continue));
    proptest::prop_assert_eq!(run.pc(), entry);
    Ok(())
}

#[test]
fn together_join_waits_for_all_branches() -> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let mut store = ValueStore::new();
    let accumulator = SlotIdx::new(0);
    let output = SlotIdx::new(1);
    let next_step = StepIdx::new(5);

    list_in_slot(&mut run, &mut store, accumulator, vec![SlotValue::I64(10)])?;
    proptest::prop_assert_eq!(run.write_slot(output, SlotValue::I64(20)), Ok(()));

    proptest::prop_assert_eq!(run.add_parallel_in_flight(2), Ok(()));
    let result = together_join(
        &mut run,
        &mut store,
        2,
        accumulator,
        Some(output),
        Some(next_step),
        StepIdx::ZERO,
    );

    proptest::prop_assert_eq!(result, Ok(vb_core::EngineSignal::Continue));
    proptest::prop_assert_eq!(run.pc(), next_step);
    let final_val = *run.read_slot(output)?;
    proptest::prop_assert!(matches!(final_val, SlotValue::List(_)));
    Ok(())
}

#[test]
fn together_start_returns_error_when_no_branches() -> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let mut store = ValueStore::new();
    let output = SlotIdx::new(0);
    let result = together_start(&mut run, &mut store, &[], StepIdx::new(2), Some(output));
    match result {
        Err(EngineError::InvalidCompiledWorkflow { reason }) => {
            proptest::prop_assert_eq!(reason, "together_start requires at least one branch");
        }
        other => {
            proptest::prop_assert_eq!(other, Ok(vb_core::EngineSignal::Continue));
        }
    }
    Ok(())
}

#[test]
fn together_start_returns_error_when_output_missing() -> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let mut store = ValueStore::new();
    let result = together_start(
        &mut run,
        &mut store,
        &[StepIdx::new(1)],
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
    proptest::prop_assert_eq!(run.parallel_in_flight(), 0);
    proptest::prop_assert_eq!(store.total_arena_count(), 0);
    Ok(())
}

#[test]
fn together_start_creates_empty_accumulator_list() -> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let mut store = ValueStore::new();
    let output = SlotIdx::new(0);
    let result = together_start(
        &mut run,
        &mut store,
        &[StepIdx::new(1)],
        StepIdx::new(2),
        Some(output),
    );
    proptest::prop_assert_eq!(result, Ok(vb_core::EngineSignal::Continue));
    match *run.read_slot(output)? {
        SlotValue::List(id) => {
            let items = store.list(id)?;
            proptest::prop_assert_eq!(items.len(), 0);
        }
        other => {
            proptest::prop_assert_eq!(other, SlotValue::I64(0));
        }
    }
    Ok(())
}

#[test]
fn together_branch_appends_previous_result_for_nonzero_branch()
-> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let mut store = ValueStore::new();
    let accumulator = SlotIdx::new(0);
    let output = SlotIdx::new(1);
    let entry = StepIdx::new(3);
    list_in_slot(&mut run, &mut store, accumulator, vec![SlotValue::I64(10)])?;
    proptest::prop_assert_eq!(run.write_slot(output, SlotValue::I64(20)), Ok(()));
    let result = together_branch(
        &mut run,
        &mut store,
        1,
        entry,
        StepIdx::new(4),
        accumulator,
        Some(output),
    );
    proptest::prop_assert_eq!(result, Ok(vb_core::EngineSignal::Continue));
    proptest::prop_assert_eq!(run.pc(), entry);
    match *run.read_slot(accumulator)? {
        SlotValue::List(id) => {
            let items = store.list(id)?;
            proptest::prop_assert_eq!(items.len(), 2);
            proptest::prop_assert_eq!(items.get(0), Some(&SlotValue::I64(10)));
            proptest::prop_assert_eq!(items.get(1), Some(&SlotValue::I64(20)));
        }
        other => {
            proptest::prop_assert_eq!(other, SlotValue::I64(0));
        }
    }
    Ok(())
}

#[test]
fn together_branch_returns_error_when_output_missing_for_nonzero_branch()
-> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let mut store = ValueStore::new();
    let accumulator = SlotIdx::new(0);
    list_in_slot(&mut run, &mut store, accumulator, vec![SlotValue::I64(10)])?;
    let result = together_branch(
        &mut run,
        &mut store,
        BranchIdx::new(1),
        StepIdx::new(3),
        StepIdx::new(4),
        accumulator,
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
fn together_join_returns_error_when_output_missing() -> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let mut store = ValueStore::new();
    let accumulator = SlotIdx::new(0);
    list_in_slot(&mut run, &mut store, accumulator, vec![SlotValue::I64(10)])?;
    proptest::prop_assert_eq!(run.add_parallel_in_flight(1), Ok(()));
    let result = together_join(
        &mut run,
        &mut store,
        1,
        accumulator,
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
fn together_join_returns_error_when_next_missing() -> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let mut store = ValueStore::new();
    let accumulator = SlotIdx::new(0);
    let output = SlotIdx::new(1);
    list_in_slot(&mut run, &mut store, accumulator, vec![])?;
    proptest::prop_assert_eq!(run.write_slot(output, SlotValue::I64(10)), Ok(()));
    proptest::prop_assert_eq!(run.add_parallel_in_flight(1), Ok(()));
    let result = together_join(
        &mut run,
        &mut store,
        1,
        accumulator,
        Some(output),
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
    proptest::prop_assert_eq!(run.parallel_in_flight(), 1);
    proptest::prop_assert_eq!(run.read_slot(output).copied(), Ok(SlotValue::I64(10)));
    Ok(())
}

#[test]
fn together_join_invalid_next_does_not_mutate_output_or_parallel_count()
-> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame_with(2, 2)?;
    let mut store = ValueStore::new();
    let accumulator = SlotIdx::new(0);
    let output = SlotIdx::new(1);
    list_in_slot(&mut run, &mut store, accumulator, vec![SlotValue::I64(7)])?;
    proptest::prop_assert_eq!(run.write_slot(output, SlotValue::I64(8)), Ok(()));
    proptest::prop_assert_eq!(run.add_parallel_in_flight(1), Ok(()));

    let result = together_join(
        &mut run,
        &mut store,
        1,
        accumulator,
        Some(output),
        Some(StepIdx::new(3)),
        StepIdx::ZERO,
    );

    proptest::prop_assert_eq!(
        result,
        Err(EngineError::InvalidProgramCounter {
            step: StepIdx::new(3)
        })
    );
    proptest::prop_assert_eq!(run.parallel_in_flight(), 1);
    proptest::prop_assert_eq!(run.read_slot(output).copied(), Ok(SlotValue::I64(8)));
    Ok(())
}

#[test]
fn together_start_increments_executed_counter() -> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let mut store = ValueStore::new();
    let output = SlotIdx::new(0);
    let executed_before = run.executed();
    let result = together_start(
        &mut run,
        &mut store,
        &[StepIdx::new(1)],
        StepIdx::new(2),
        Some(output),
    );
    proptest::prop_assert_eq!(result, Ok(vb_core::EngineSignal::Continue));
    proptest::prop_assert_eq!(run.executed(), executed_before + 1);
    Ok(())
}

#[test]
fn together_start_one_branch_jumps_to_that_branch() -> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let mut store = ValueStore::new();
    let output = SlotIdx::new(0);
    let branch_a = StepIdx::new(5);
    let result = together_start(
        &mut run,
        &mut store,
        &[branch_a],
        StepIdx::new(2),
        Some(output),
    );
    proptest::prop_assert_eq!(result, Ok(vb_core::EngineSignal::Continue));
    proptest::prop_assert_eq!(run.pc(), branch_a);
    Ok(())
}

#[test]
fn together_start_two_branches_jumps_to_first() -> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let mut store = ValueStore::new();
    let output = SlotIdx::new(0);
    let branch_a = StepIdx::new(3);
    let branch_b = StepIdx::new(4);
    let result = together_start(
        &mut run,
        &mut store,
        &[branch_a, branch_b],
        StepIdx::new(2),
        Some(output),
    );
    proptest::prop_assert_eq!(result, Ok(vb_core::EngineSignal::Continue));
    proptest::prop_assert_eq!(run.pc(), branch_a);
    Ok(())
}

#[test]
fn together_branch_zero_does_not_append_to_accumulator() -> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let mut store = ValueStore::new();
    let accumulator = SlotIdx::new(0);
    let output = SlotIdx::new(1);
    let entry = StepIdx::new(3);
    list_in_slot(&mut run, &mut store, accumulator, vec![])?;
    proptest::prop_assert_eq!(run.write_slot(output, SlotValue::I64(42)), Ok(()));
    let result = together_branch(
        &mut run,
        &mut store,
        0,
        entry,
        StepIdx::new(4),
        accumulator,
        Some(output),
    );
    proptest::prop_assert_eq!(result, Ok(vb_core::EngineSignal::Continue));
    match *run.read_slot(accumulator)? {
        SlotValue::List(id) => {
            proptest::prop_assert_eq!(store.list(id)?.len(), 0);
        }
        other => {
            proptest::prop_assert_eq!(other, SlotValue::I64(0));
        }
    }
    Ok(())
}

#[test]
fn together_branch_nonzero_appends_to_accumulator() -> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let mut store = ValueStore::new();
    let accumulator = SlotIdx::new(0);
    let output = SlotIdx::new(1);
    let entry = StepIdx::new(3);
    list_in_slot(&mut run, &mut store, accumulator, vec![])?;
    proptest::prop_assert_eq!(run.write_slot(output, SlotValue::I64(99)), Ok(()));
    let result = together_branch(
        &mut run,
        &mut store,
        1,
        entry,
        StepIdx::new(4),
        accumulator,
        Some(output),
    );
    proptest::prop_assert_eq!(result, Ok(vb_core::EngineSignal::Continue));
    match *run.read_slot(accumulator)? {
        SlotValue::List(id) => {
            let items = store.list(id)?;
            proptest::prop_assert_eq!(items.len(), 1);
            proptest::prop_assert_eq!(items.get(0), Some(&SlotValue::I64(99)));
        }
        other => {
            proptest::prop_assert_eq!(other, SlotValue::I64(0));
        }
    }
    Ok(())
}

#[test]
fn together_branch_nonzero_returns_error_when_accumulator_is_not_list()
-> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let mut store = ValueStore::new();
    let accumulator = SlotIdx::new(0);
    let output = SlotIdx::new(1);
    proptest::prop_assert_eq!(run.write_slot(accumulator, SlotValue::I64(42)), Ok(()));
    proptest::prop_assert_eq!(run.write_slot(output, SlotValue::I64(10)), Ok(()));
    let result = together_branch(
        &mut run,
        &mut store,
        1,
        StepIdx::new(3),
        StepIdx::new(4),
        accumulator,
        Some(output),
    );
    match result {
        Err(EngineError::TypeMismatch { expected, found }) => {
            proptest::prop_assert_eq!(expected, "list");
            proptest::prop_assert_eq!(found, "number");
        }
        other => {
            proptest::prop_assert_eq!(other, Ok(vb_core::EngineSignal::Continue));
        }
    }
    Ok(())
}

#[test]
fn together_join_appends_non_null_non_list_last_result() -> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let mut store = ValueStore::new();
    let accumulator = SlotIdx::new(0);
    let output = SlotIdx::new(1);
    let next_step = StepIdx::new(5);
    list_in_slot(&mut run, &mut store, accumulator, vec![SlotValue::I64(10)])?;
    proptest::prop_assert_eq!(run.write_slot(output, SlotValue::I64(20)), Ok(()));
    proptest::prop_assert_eq!(run.add_parallel_in_flight(1), Ok(()));
    let result = together_join(
        &mut run,
        &mut store,
        1,
        accumulator,
        Some(output),
        Some(next_step),
        StepIdx::ZERO,
    );
    proptest::prop_assert_eq!(result, Ok(vb_core::EngineSignal::Continue));
    match *run.read_slot(output)? {
        SlotValue::List(id) => {
            let items = store.list(id)?;
            proptest::prop_assert_eq!(items.len(), 2);
            proptest::prop_assert_eq!(items.get(0), Some(&SlotValue::I64(10)));
            proptest::prop_assert_eq!(items.get(1), Some(&SlotValue::I64(20)));
        }
        other => {
            proptest::prop_assert_eq!(other, SlotValue::I64(0));
        }
    }
    Ok(())
}

#[test]
fn together_join_with_non_list_accumulator_uses_accumulator_value()
-> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let mut store = ValueStore::new();
    let accumulator = SlotIdx::new(0);
    let output = SlotIdx::new(1);
    let next_step = StepIdx::new(5);
    proptest::prop_assert_eq!(run.write_slot(accumulator, SlotValue::I64(42)), Ok(()));
    proptest::prop_assert_eq!(run.write_slot(output, SlotValue::I64(99)), Ok(()));
    proptest::prop_assert_eq!(run.add_parallel_in_flight(1), Ok(()));
    let result = together_join(
        &mut run,
        &mut store,
        1,
        accumulator,
        Some(output),
        Some(next_step),
        StepIdx::ZERO,
    );
    proptest::prop_assert_eq!(result, Ok(vb_core::EngineSignal::Continue));
    proptest::prop_assert_eq!(*run.read_slot(output)?, SlotValue::I64(42));
    Ok(())
}

#[test]
fn together_join_with_distinct_null_result_appends_null() -> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let mut store = ValueStore::new();
    let accumulator = SlotIdx::new(0);
    let output = SlotIdx::new(1);
    let next_step = StepIdx::new(5);
    list_in_slot(&mut run, &mut store, accumulator, vec![SlotValue::I64(10)])?;
    proptest::prop_assert_eq!(run.write_slot(output, SlotValue::Null), Ok(()));
    proptest::prop_assert_eq!(run.add_parallel_in_flight(1), Ok(()));
    let result = together_join(
        &mut run,
        &mut store,
        1,
        accumulator,
        Some(output),
        Some(next_step),
        StepIdx::ZERO,
    );
    proptest::prop_assert_eq!(result, Ok(vb_core::EngineSignal::Continue));
    match *run.read_slot(output)? {
        SlotValue::List(id) => {
            let items = store.list(id)?;
            proptest::prop_assert_eq!(items.len(), 2);
            proptest::prop_assert_eq!(items.get(1), Some(&SlotValue::Null));
            proptest::prop_assert_eq!(items.get(0), Some(&SlotValue::I64(10)));
        }
        other => {
            proptest::prop_assert_eq!(other, SlotValue::I64(0));
        }
    }
    Ok(())
}

#[test]
fn together_join_with_distinct_list_result_appends_nested_list()
-> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let mut store = ValueStore::new();
    let accumulator = SlotIdx::new(0);
    let output = SlotIdx::new(1);
    let next_step = StepIdx::new(5);
    list_in_slot(&mut run, &mut store, accumulator, vec![SlotValue::I64(10)])?;
    let list_id = store.insert_list(vec![SlotValue::I64(20)].into_boxed_slice())?;
    proptest::prop_assert_eq!(run.write_slot(output, SlotValue::List(list_id)), Ok(()));
    proptest::prop_assert_eq!(run.add_parallel_in_flight(1), Ok(()));
    let result = together_join(
        &mut run,
        &mut store,
        1,
        accumulator,
        Some(output),
        Some(next_step),
        StepIdx::ZERO,
    );
    proptest::prop_assert_eq!(result, Ok(vb_core::EngineSignal::Continue));
    match *run.read_slot(output)? {
        SlotValue::List(id) => {
            let items = store.list(id)?;
            proptest::prop_assert_eq!(items, &[SlotValue::I64(10), SlotValue::List(list_id)]);
        }
        other => {
            proptest::prop_assert_eq!(other, SlotValue::I64(0));
        }
    }
    Ok(())
}

#[test]
fn together_join_legacy_aliased_accumulator_does_not_append_itself()
-> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let mut store = ValueStore::new();
    let slot = SlotIdx::new(0);
    let value = SlotValue::F64(vb_core::FiniteF64::new(2.5)?);
    let id = store.insert_list_with_taint(
        Box::from([SlotValue::I64(7), value]),
        Box::from([Taint::Secret, Taint::DerivedFromSecret]),
    )?;
    run.write_slot_with_taint(slot, SlotValue::List(id), Taint::Secret)?;
    run.add_parallel_in_flight(1)?;
    together_join(
        &mut run,
        &mut store,
        1,
        slot,
        Some(slot),
        Some(StepIdx::new(5)),
        StepIdx::ZERO,
    )?;
    proptest::prop_assert_eq!(*run.read_slot(slot)?, SlotValue::List(id));
    proptest::prop_assert_eq!(store.list(id)?, &[SlotValue::I64(7), value]);
    proptest::prop_assert_eq!(
        store.list_item_with_taint(id, 0)?,
        (SlotValue::I64(7), Taint::Secret)
    );
    proptest::prop_assert_eq!(
        store.list_item_with_taint(id, 1)?,
        (value, Taint::DerivedFromSecret)
    );
    proptest::prop_assert_eq!(run.read_taint(slot)?, Taint::Secret);
    proptest::prop_assert_eq!(run.parallel_in_flight(), 0);
    Ok(())
}

#[test]
fn together_join_distinct_slots_with_same_list_handle_still_append()
-> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let mut store = ValueStore::new();
    let accumulator = SlotIdx::new(0);
    let output = SlotIdx::new(1);
    let id = store.insert_list_with_taint(
        Box::from([SlotValue::I64(7)]),
        Box::from([Taint::DerivedFromSecret]),
    )?;
    run.write_slot_with_taint(accumulator, SlotValue::List(id), Taint::DerivedFromSecret)?;
    run.write_slot_with_taint(output, SlotValue::List(id), Taint::Secret)?;
    run.add_parallel_in_flight(1)?;
    together_join(
        &mut run,
        &mut store,
        1,
        accumulator,
        Some(output),
        Some(StepIdx::new(5)),
        StepIdx::ZERO,
    )?;
    let SlotValue::List(result) = *run.read_slot(output)? else {
        return Err(EngineError::TypeMismatch {
            expected: "list",
            found: "other",
        }
        .into());
    };
    proptest::prop_assert_eq!(
        store.list(result)?,
        &[SlotValue::I64(7), SlotValue::List(id)]
    );
    proptest::prop_assert_eq!(
        store.list_item_with_taint(result, 0)?,
        (SlotValue::I64(7), Taint::DerivedFromSecret)
    );
    proptest::prop_assert_eq!(
        store.list_item_with_taint(result, 1)?,
        (SlotValue::List(id), Taint::Secret)
    );
    proptest::prop_assert_eq!(run.read_taint(output)?, Taint::Secret);
    proptest::prop_assert_eq!(run.parallel_in_flight(), 0);
    Ok(())
}
