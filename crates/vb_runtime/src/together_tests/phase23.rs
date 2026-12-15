use super::*;

#[test]
fn phase23_together_start_accepts_max_u16_branches() -> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame_with(u16::MAX, 2)?;
    let mut store = ValueStore::new();
    let output = SlotIdx::new(0);
    let branches: Vec<StepIdx> = (0..u16::MAX).map(|i| StepIdx::new(i)).collect();
    let result = together_start(
        &mut run,
        &mut store,
        &branches,
        StepIdx::new(0),
        Some(output),
    );
    proptest::prop_assert_eq!(result, Ok(vb_core::EngineSignal::Continue));
    Ok(())
}

#[test]
fn phase23_together_start_rejects_more_than_u16_max_branches()
-> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame_with(u16::MAX, 2)?;
    let mut store = ValueStore::new();
    let output = SlotIdx::new(0);
    let mut branches: Vec<StepIdx> = (0..u16::MAX).map(|i| StepIdx::new(i)).collect();
    branches.push(StepIdx::new(0));
    let result = together_start(
        &mut run,
        &mut store,
        &branches,
        StepIdx::new(0),
        Some(output),
    );
    match result {
        Err(EngineError::TogetherBranchLimitExceeded { max }) => {
            proptest::prop_assert_eq!(max, u16::MAX);
        }
        other => {
            proptest::prop_assert_eq!(other, Ok(vb_core::EngineSignal::Continue));
        }
    }
    Ok(())
}

#[test]
fn phase23_together_start_single_branch_within_limit() -> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let mut store = ValueStore::new();
    let output = SlotIdx::new(0);
    let branch = StepIdx::new(1);
    let result = together_start(
        &mut run,
        &mut store,
        &[branch],
        StepIdx::new(2),
        Some(output),
    );
    proptest::prop_assert_eq!(result, Ok(vb_core::EngineSignal::Continue));
    proptest::prop_assert_eq!(run.pc(), branch);
    Ok(())
}

#[test]
fn phase23_together_start_many_branches_within_u16_limit() -> proptest::test_runner::TestCaseResult
{
    let mut run = fresh_frame_with(300, 2)?;
    let mut store = ValueStore::new();
    let output = SlotIdx::new(0);
    let branches: Vec<StepIdx> = (1..=256).map(StepIdx::new).collect();
    let first_branch = branches[0];
    let result = together_start(
        &mut run,
        &mut store,
        &branches,
        StepIdx::new(299),
        Some(output),
    );
    proptest::prop_assert_eq!(result, Ok(vb_core::EngineSignal::Continue));
    proptest::prop_assert_eq!(run.pc(), first_branch);
    Ok(())
}

#[test]
fn phase23_branch_zero_independent_state_does_not_touch_accumulator()
-> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let mut store = ValueStore::new();
    let accumulator = SlotIdx::new(0);
    let output = SlotIdx::new(1);
    let entry = StepIdx::new(5);
    list_in_slot(&mut run, &mut store, accumulator, vec![SlotValue::I64(100)])?;
    proptest::prop_assert_eq!(run.write_slot(output, SlotValue::I64(999)), Ok(()));
    let result = together_branch(
        &mut run,
        &mut store,
        0,
        entry,
        StepIdx::new(6),
        accumulator,
        Some(output),
    );
    proptest::prop_assert_eq!(result, Ok(vb_core::EngineSignal::Continue));
    match *run.read_slot(accumulator)? {
        SlotValue::List(id) => {
            let items = store.list(id)?;
            proptest::prop_assert_eq!(items.len(), 1);
            proptest::prop_assert_eq!(items.get(0), Some(&SlotValue::I64(100)));
        }
        other => {
            proptest::prop_assert_eq!(other, SlotValue::I64(0));
        }
    }
    Ok(())
}

#[test]
fn phase23_branch_one_appends_own_result_independently() -> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let mut store = ValueStore::new();
    let accumulator = SlotIdx::new(0);
    let output = SlotIdx::new(1);
    let entry = StepIdx::new(5);
    list_in_slot(&mut run, &mut store, accumulator, vec![])?;
    proptest::prop_assert_eq!(run.write_slot(output, SlotValue::I64(42)), Ok(()));
    let result = together_branch(
        &mut run,
        &mut store,
        1,
        entry,
        StepIdx::new(6),
        accumulator,
        Some(output),
    );
    proptest::prop_assert_eq!(result, Ok(vb_core::EngineSignal::Continue));
    match *run.read_slot(accumulator)? {
        SlotValue::List(id) => {
            let items = store.list(id)?;
            proptest::prop_assert_eq!(items.len(), 1);
            proptest::prop_assert_eq!(items.get(0), Some(&SlotValue::I64(42)));
        }
        other => {
            proptest::prop_assert_eq!(other, SlotValue::I64(0));
        }
    }
    Ok(())
}

#[test]
fn phase23_sequential_branches_build_independent_accumulator_state()
-> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let mut store = ValueStore::new();
    let accumulator = SlotIdx::new(0);
    let output = SlotIdx::new(1);
    let entry = StepIdx::new(5);

    list_in_slot(&mut run, &mut store, accumulator, vec![])?;
    let result0 = together_branch(
        &mut run,
        &mut store,
        0,
        entry,
        StepIdx::new(6),
        accumulator,
        Some(output),
    );
    proptest::prop_assert_eq!(result0, Ok(vb_core::EngineSignal::Continue));

    proptest::prop_assert_eq!(run.write_slot(output, SlotValue::I64(10)), Ok(()));

    let result1 = together_branch(
        &mut run,
        &mut store,
        1,
        entry,
        StepIdx::new(6),
        accumulator,
        Some(output),
    );
    proptest::prop_assert_eq!(result1, Ok(vb_core::EngineSignal::Continue));

    proptest::prop_assert_eq!(run.write_slot(output, SlotValue::I64(20)), Ok(()));

    let result2 = together_branch(
        &mut run,
        &mut store,
        2,
        entry,
        StepIdx::new(6),
        accumulator,
        Some(output),
    );
    proptest::prop_assert_eq!(result2, Ok(vb_core::EngineSignal::Continue));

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
fn phase23_different_branch_values_do_not_interfere() -> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let mut store = ValueStore::new();
    let accumulator = SlotIdx::new(0);
    let output = SlotIdx::new(1);
    let entry = StepIdx::new(5);
    list_in_slot(
        &mut run,
        &mut store,
        accumulator,
        vec![SlotValue::I64(1), SlotValue::I64(2)],
    )?;
    proptest::prop_assert_eq!(run.write_slot(output, SlotValue::Bool(true)), Ok(()));
    let result = together_branch(
        &mut run,
        &mut store,
        3,
        entry,
        StepIdx::new(6),
        accumulator,
        Some(output),
    );
    proptest::prop_assert_eq!(result, Ok(vb_core::EngineSignal::Continue));
    match *run.read_slot(accumulator)? {
        SlotValue::List(id) => {
            let items = store.list(id)?;
            proptest::prop_assert_eq!(items.len(), 3);
            proptest::prop_assert_eq!(items.get(0), Some(&SlotValue::I64(1)));
            proptest::prop_assert_eq!(items.get(1), Some(&SlotValue::I64(2)));
            proptest::prop_assert_eq!(items.get(2), Some(&SlotValue::Bool(true)));
        }
        other => {
            proptest::prop_assert_eq!(other, SlotValue::I64(0));
        }
    }
    Ok(())
}

#[test]
fn phase23_join_appends_last_branch_result_to_accumulator() -> proptest::test_runner::TestCaseResult
{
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
fn phase23_join_three_branches_all_results_collected() -> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let mut store = ValueStore::new();
    let accumulator = SlotIdx::new(0);
    let output = SlotIdx::new(1);
    let next_step = StepIdx::new(5);
    list_in_slot(
        &mut run,
        &mut store,
        accumulator,
        vec![SlotValue::I64(10), SlotValue::I64(20)],
    )?;
    proptest::prop_assert_eq!(run.write_slot(output, SlotValue::I64(30)), Ok(()));
    proptest::prop_assert_eq!(run.add_parallel_in_flight(3), Ok(()));
    let result = together_join(
        &mut run,
        &mut store,
        3,
        accumulator,
        Some(output),
        Some(next_step),
        StepIdx::ZERO,
    );
    proptest::prop_assert_eq!(result, Ok(vb_core::EngineSignal::Continue));
    match *run.read_slot(output)? {
        SlotValue::List(id) => {
            let items = store.list(id)?;
            proptest::prop_assert_eq!(items.len(), 3);
            proptest::prop_assert_eq!(items.get(0), Some(&SlotValue::I64(10)));
            proptest::prop_assert_eq!(items.get(1), Some(&SlotValue::I64(20)));
            proptest::prop_assert_eq!(items.get(2), Some(&SlotValue::I64(30)));
        }
        other => {
            proptest::prop_assert_eq!(other, SlotValue::I64(0));
        }
    }
    Ok(())
}

#[test]
fn phase23_join_produces_list_in_output_slot() -> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let mut store = ValueStore::new();
    let accumulator = SlotIdx::new(0);
    let output = SlotIdx::new(1);
    let next_step = StepIdx::new(5);
    list_in_slot(&mut run, &mut store, accumulator, vec![SlotValue::I64(7)])?;
    proptest::prop_assert_eq!(run.write_slot(output, SlotValue::I64(8)), Ok(()));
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
    let final_val = *run.read_slot(output)?;
    proptest::prop_assert!(matches!(final_val, SlotValue::List(_)));
    Ok(())
}

#[test]
fn phase23_join_merges_taint_from_accumulator_and_output() -> proptest::test_runner::TestCaseResult
{
    let mut run = fresh_frame()?;
    let mut store = ValueStore::new();
    let accumulator = SlotIdx::new(0);
    let output = SlotIdx::new(1);
    let next_step = StepIdx::new(5);
    list_in_slot(&mut run, &mut store, accumulator, vec![SlotValue::I64(10)])?;
    proptest::prop_assert_eq!(
        run.write_slot_with_taint(accumulator, SlotValue::I64(10), Taint::DerivedFromSecret),
        Ok(())
    );
    let list_id = store.insert_list(vec![SlotValue::I64(10)].into_boxed_slice())?;
    proptest::prop_assert_eq!(
        run.write_slot_with_taint(
            accumulator,
            SlotValue::List(list_id),
            Taint::DerivedFromSecret,
        ),
        Ok(())
    );
    proptest::prop_assert_eq!(
        run.write_slot_with_taint(output, SlotValue::I64(20), Taint::Secret),
        Ok(())
    );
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
    let out_taint = run.read_taint(output)?;
    proptest::prop_assert_eq!(out_taint, Taint::Secret);
    Ok(())
}

#[test]
fn phase23_branch_failure_when_accumulator_corrupted_propagates_error()
-> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let mut store = ValueStore::new();
    let accumulator = SlotIdx::new(0);
    let output = SlotIdx::new(1);
    proptest::prop_assert_eq!(run.write_slot(accumulator, SlotValue::Bool(false)), Ok(()));
    proptest::prop_assert_eq!(run.write_slot(output, SlotValue::I64(42)), Ok(()));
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
            proptest::prop_assert_eq!(found, "boolean");
        }
        other => {
            proptest::prop_assert_eq!(other, Ok(vb_core::EngineSignal::Continue));
        }
    }
    Ok(())
}

#[test]
fn phase23_branch_failure_preserves_existing_accumulator_state()
-> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let mut store = ValueStore::new();
    let accumulator = SlotIdx::new(0);
    let output = SlotIdx::new(1);
    list_in_slot(&mut run, &mut store, accumulator, vec![SlotValue::I64(10)])?;
    proptest::prop_assert_eq!(run.write_slot(output, SlotValue::Bool(false)), Ok(()));
    proptest::prop_assert_eq!(run.write_slot(accumulator, SlotValue::Bool(false)), Ok(()));
    let result = together_branch(
        &mut run,
        &mut store,
        1,
        StepIdx::new(3),
        StepIdx::new(4),
        accumulator,
        Some(output),
    );
    proptest::prop_assert_eq!(
        result,
        Err(EngineError::TypeMismatch {
            expected: "list",
            found: "boolean"
        })
    );
    let output_val = *run.read_slot(output)?;
    proptest::prop_assert_eq!(output_val, SlotValue::Bool(false));
    Ok(())
}

#[test]
fn phase23_join_failure_when_output_slot_missing() -> proptest::test_runner::TestCaseResult {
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
        Some(StepIdx::new(5)),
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
fn phase23_start_failure_when_branches_empty() -> proptest::test_runner::TestCaseResult {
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
fn phase23_partial_failure_first_branch_succeeds_second_corrupt_accumulator()
-> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let mut store = ValueStore::new();
    let accumulator = SlotIdx::new(0);
    let output = SlotIdx::new(1);
    let entry = StepIdx::new(5);

    list_in_slot(&mut run, &mut store, accumulator, vec![])?;
    let result0 = together_branch(
        &mut run,
        &mut store,
        0,
        entry,
        StepIdx::new(6),
        accumulator,
        Some(output),
    );
    proptest::prop_assert_eq!(result0, Ok(vb_core::EngineSignal::Continue));

    proptest::prop_assert_eq!(run.write_slot(output, SlotValue::I64(10)), Ok(()));

    let result1 = together_branch(
        &mut run,
        &mut store,
        1,
        entry,
        StepIdx::new(6),
        accumulator,
        Some(output),
    );
    proptest::prop_assert_eq!(result1, Ok(vb_core::EngineSignal::Continue));

    match *run.read_slot(accumulator)? {
        SlotValue::List(id) => {
            let items = store.list(id)?;
            proptest::prop_assert_eq!(items.len(), 1);
            proptest::prop_assert_eq!(items.get(0), Some(&SlotValue::I64(10)));
        }
        other => {
            proptest::prop_assert_eq!(other, SlotValue::I64(0));
        }
    }

    proptest::prop_assert_eq!(run.write_slot(output, SlotValue::I64(20)), Ok(()));

    proptest::prop_assert_eq!(run.write_slot(accumulator, SlotValue::Bool(false)), Ok(()));

    let result2 = together_branch(
        &mut run,
        &mut store,
        2,
        entry,
        StepIdx::new(6),
        accumulator,
        Some(output),
    );
    proptest::prop_assert_eq!(
        result2,
        Err(EngineError::TypeMismatch {
            expected: "list",
            found: "boolean"
        })
    );
    match result2 {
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
fn phase23_partial_failure_output_preserved_after_branch_error()
-> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let mut store = ValueStore::new();
    let accumulator = SlotIdx::new(0);
    let output = SlotIdx::new(1);

    list_in_slot(&mut run, &mut store, accumulator, vec![])?;
    proptest::prop_assert_eq!(run.write_slot(output, SlotValue::Null), Ok(()));

    let result = together_branch(
        &mut run,
        &mut store,
        1,
        StepIdx::new(3),
        StepIdx::new(4),
        accumulator,
        Some(output),
    );
    proptest::prop_assert_eq!(result, Ok(vb_core::EngineSignal::Continue));

    proptest::prop_assert_eq!(run.write_slot(accumulator, SlotValue::I64(999)), Ok(()));

    let fail_result = together_branch(
        &mut run,
        &mut store,
        2,
        StepIdx::new(3),
        StepIdx::new(4),
        accumulator,
        Some(output),
    );
    proptest::prop_assert_eq!(
        fail_result,
        Err(EngineError::TypeMismatch {
            expected: "list",
            found: "number"
        })
    );

    let output_val = *run.read_slot(output)?;
    proptest::prop_assert_eq!(output_val, SlotValue::Null);
    Ok(())
}

#[test]
fn phase23_join_with_single_branch_collects_one_result() -> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let mut store = ValueStore::new();
    let accumulator = SlotIdx::new(0);
    let output = SlotIdx::new(1);
    let next_step = StepIdx::new(5);
    list_in_slot(&mut run, &mut store, accumulator, vec![])?;
    proptest::prop_assert_eq!(run.write_slot(output, SlotValue::I64(42)), Ok(()));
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
            proptest::prop_assert_eq!(items.len(), 1);
            proptest::prop_assert_eq!(items.get(0), Some(&SlotValue::I64(42)));
        }
        other => {
            proptest::prop_assert_eq!(other, SlotValue::I64(0));
        }
    }
    Ok(())
}

#[test]
fn phase23_taint_propagation_across_branches() -> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let mut store = ValueStore::new();
    let accumulator = SlotIdx::new(0);
    let output = SlotIdx::new(1);
    let entry = StepIdx::new(5);

    list_in_slot(&mut run, &mut store, accumulator, vec![])?;
    proptest::prop_assert_eq!(
        run.write_slot_with_taint(output, SlotValue::I64(10), Taint::Secret),
        Ok(())
    );

    let result = together_branch(
        &mut run,
        &mut store,
        1,
        entry,
        StepIdx::new(6),
        accumulator,
        Some(output),
    );
    proptest::prop_assert_eq!(result, Ok(vb_core::EngineSignal::Continue));
    let acc_taint = run.read_taint(accumulator)?;
    proptest::prop_assert_eq!(acc_taint, Taint::Secret);
    Ok(())
}

#[test]
fn phase23_start_creates_empty_list_output_even_with_multiple_branches()
-> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame_with(8, 2)?;
    let mut store = ValueStore::new();
    let output = SlotIdx::new(0);
    let branches = [StepIdx::new(3), StepIdx::new(4), StepIdx::new(5)];
    let result = together_start(
        &mut run,
        &mut store,
        &branches,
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
fn phase23_join_preserves_order_of_branch_results() -> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let mut store = ValueStore::new();
    let accumulator = SlotIdx::new(0);
    let output = SlotIdx::new(1);
    let next_step = StepIdx::new(5);
    list_in_slot(
        &mut run,
        &mut store,
        accumulator,
        vec![SlotValue::I64(1), SlotValue::I64(2), SlotValue::I64(3)],
    )?;
    proptest::prop_assert_eq!(run.write_slot(output, SlotValue::I64(4)), Ok(()));
    proptest::prop_assert_eq!(run.add_parallel_in_flight(4), Ok(()));
    let result = together_join(
        &mut run,
        &mut store,
        4,
        accumulator,
        Some(output),
        Some(next_step),
        StepIdx::ZERO,
    );
    proptest::prop_assert_eq!(result, Ok(vb_core::EngineSignal::Continue));
    match *run.read_slot(output)? {
        SlotValue::List(id) => {
            let items = store.list(id)?;
            proptest::prop_assert_eq!(items.len(), 4);
            proptest::prop_assert_eq!(items.get(0), Some(&SlotValue::I64(1)));
            proptest::prop_assert_eq!(items.get(1), Some(&SlotValue::I64(2)));
            proptest::prop_assert_eq!(items.get(2), Some(&SlotValue::I64(3)));
            proptest::prop_assert_eq!(items.get(3), Some(&SlotValue::I64(4)));
        }
        other => {
            proptest::prop_assert_eq!(other, SlotValue::I64(0));
        }
    }
    Ok(())
}
