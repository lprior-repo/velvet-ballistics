use super::*;

#[test]
fn phase23_together_start_accepts_max_u16_branches() {
    let mut run = fresh_frame_with(u16::MAX, 2);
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
    assert_eq!(result, Ok(vb_core::EngineSignal::Continue));
}

#[test]
fn phase23_together_start_rejects_more_than_u16_max_branches() {
    let mut run = fresh_frame_with(u16::MAX, 2);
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
            assert_eq!(max, u16::MAX);
        }
        other => {
            assert_eq!(other, Ok(vb_core::EngineSignal::Continue));
        }
    }
}

#[test]
fn phase23_together_start_single_branch_within_limit() {
    let mut run = fresh_frame();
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
    assert_eq!(result, Ok(vb_core::EngineSignal::Continue));
    assert_eq!(run.pc(), branch);
}

#[test]
fn phase23_together_start_many_branches_within_u16_limit() {
    let mut run = fresh_frame_with(300, 2);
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
    assert_eq!(result, Ok(vb_core::EngineSignal::Continue));
    assert_eq!(run.pc(), first_branch);
}

#[test]
fn phase23_branch_zero_independent_state_does_not_touch_accumulator() {
    let mut run = fresh_frame();
    let mut store = ValueStore::new();
    let accumulator = SlotIdx::new(0);
    let output = SlotIdx::new(1);
    let entry = StepIdx::new(5);
    list_in_slot(&mut run, &mut store, accumulator, vec![SlotValue::I64(100)]);
    assert_eq!(run.write_slot(output, SlotValue::I64(999)), Ok(()));
    let result = together_branch(
        &mut run,
        &mut store,
        0,
        entry,
        StepIdx::new(6),
        accumulator,
        Some(output),
    );
    assert_eq!(result, Ok(vb_core::EngineSignal::Continue));
    match *run
        .read_slot(accumulator)
        .ok()
        .unwrap_or_else(|| panic!("must read"))
    {
        SlotValue::List(id) => {
            let items = store.list(id).ok().unwrap_or_else(|| panic!("must read"));
            assert_eq!(items.len(), 1);
            assert_eq!(items.get(0), Some(&SlotValue::I64(100)));
        }
        other => {
            assert_eq!(other, SlotValue::I64(0));
        }
    }
}

#[test]
fn phase23_branch_one_appends_own_result_independently() {
    let mut run = fresh_frame();
    let mut store = ValueStore::new();
    let accumulator = SlotIdx::new(0);
    let output = SlotIdx::new(1);
    let entry = StepIdx::new(5);
    list_in_slot(&mut run, &mut store, accumulator, vec![]);
    assert_eq!(run.write_slot(output, SlotValue::I64(42)), Ok(()));
    let result = together_branch(
        &mut run,
        &mut store,
        1,
        entry,
        StepIdx::new(6),
        accumulator,
        Some(output),
    );
    assert_eq!(result, Ok(vb_core::EngineSignal::Continue));
    match *run
        .read_slot(accumulator)
        .ok()
        .unwrap_or_else(|| panic!("must read"))
    {
        SlotValue::List(id) => {
            let items = store.list(id).ok().unwrap_or_else(|| panic!("must read"));
            assert_eq!(items.len(), 1);
            assert_eq!(items.get(0), Some(&SlotValue::I64(42)));
        }
        other => {
            assert_eq!(other, SlotValue::I64(0));
        }
    }
}

#[test]
fn phase23_sequential_branches_build_independent_accumulator_state() {
    let mut run = fresh_frame();
    let mut store = ValueStore::new();
    let accumulator = SlotIdx::new(0);
    let output = SlotIdx::new(1);
    let entry = StepIdx::new(5);

    list_in_slot(&mut run, &mut store, accumulator, vec![]);
    let result0 = together_branch(
        &mut run,
        &mut store,
        0,
        entry,
        StepIdx::new(6),
        accumulator,
        Some(output),
    );
    assert_eq!(result0, Ok(vb_core::EngineSignal::Continue));

    assert_eq!(run.write_slot(output, SlotValue::I64(10)), Ok(()));

    let result1 = together_branch(
        &mut run,
        &mut store,
        1,
        entry,
        StepIdx::new(6),
        accumulator,
        Some(output),
    );
    assert_eq!(result1, Ok(vb_core::EngineSignal::Continue));

    assert_eq!(run.write_slot(output, SlotValue::I64(20)), Ok(()));

    let result2 = together_branch(
        &mut run,
        &mut store,
        2,
        entry,
        StepIdx::new(6),
        accumulator,
        Some(output),
    );
    assert_eq!(result2, Ok(vb_core::EngineSignal::Continue));

    match *run
        .read_slot(accumulator)
        .ok()
        .unwrap_or_else(|| panic!("must read"))
    {
        SlotValue::List(id) => {
            let items = store.list(id).ok().unwrap_or_else(|| panic!("must read"));
            assert_eq!(items.len(), 2);
            assert_eq!(items.get(0), Some(&SlotValue::I64(10)));
            assert_eq!(items.get(1), Some(&SlotValue::I64(20)));
        }
        other => {
            assert_eq!(other, SlotValue::I64(0));
        }
    }
}

#[test]
fn phase23_different_branch_values_do_not_interfere() {
    let mut run = fresh_frame();
    let mut store = ValueStore::new();
    let accumulator = SlotIdx::new(0);
    let output = SlotIdx::new(1);
    let entry = StepIdx::new(5);
    list_in_slot(
        &mut run,
        &mut store,
        accumulator,
        vec![SlotValue::I64(1), SlotValue::I64(2)],
    );
    assert_eq!(run.write_slot(output, SlotValue::Bool(true)), Ok(()));
    let result = together_branch(
        &mut run,
        &mut store,
        3,
        entry,
        StepIdx::new(6),
        accumulator,
        Some(output),
    );
    assert_eq!(result, Ok(vb_core::EngineSignal::Continue));
    match *run
        .read_slot(accumulator)
        .ok()
        .unwrap_or_else(|| panic!("must read"))
    {
        SlotValue::List(id) => {
            let items = store.list(id).ok().unwrap_or_else(|| panic!("must read"));
            assert_eq!(items.len(), 3);
            assert_eq!(items.get(0), Some(&SlotValue::I64(1)));
            assert_eq!(items.get(1), Some(&SlotValue::I64(2)));
            assert_eq!(items.get(2), Some(&SlotValue::Bool(true)));
        }
        other => {
            assert_eq!(other, SlotValue::I64(0));
        }
    }
}

#[test]
fn phase23_join_appends_last_branch_result_to_accumulator() {
    let mut run = fresh_frame();
    let mut store = ValueStore::new();
    let accumulator = SlotIdx::new(0);
    let output = SlotIdx::new(1);
    let next_step = StepIdx::new(5);
    list_in_slot(&mut run, &mut store, accumulator, vec![SlotValue::I64(10)]);
    assert_eq!(run.write_slot(output, SlotValue::I64(20)), Ok(()));
    assert!(run.add_parallel_in_flight(2).is_ok());
    let result = together_join(
        &mut run,
        &mut store,
        2,
        accumulator,
        Some(output),
        Some(next_step),
        StepIdx::ZERO,
    );
    assert_eq!(result, Ok(vb_core::EngineSignal::Continue));
    assert_eq!(run.pc(), next_step);
    match *run
        .read_slot(output)
        .ok()
        .unwrap_or_else(|| panic!("must read"))
    {
        SlotValue::List(id) => {
            let items = store.list(id).ok().unwrap_or_else(|| panic!("must read"));
            assert_eq!(items.len(), 2);
            assert_eq!(items.get(0), Some(&SlotValue::I64(10)));
            assert_eq!(items.get(1), Some(&SlotValue::I64(20)));
        }
        other => {
            assert_eq!(other, SlotValue::I64(0));
        }
    }
}

#[test]
fn phase23_join_three_branches_all_results_collected() {
    let mut run = fresh_frame();
    let mut store = ValueStore::new();
    let accumulator = SlotIdx::new(0);
    let output = SlotIdx::new(1);
    let next_step = StepIdx::new(5);
    list_in_slot(
        &mut run,
        &mut store,
        accumulator,
        vec![SlotValue::I64(10), SlotValue::I64(20)],
    );
    assert_eq!(run.write_slot(output, SlotValue::I64(30)), Ok(()));
    assert!(run.add_parallel_in_flight(3).is_ok());
    let result = together_join(
        &mut run,
        &mut store,
        3,
        accumulator,
        Some(output),
        Some(next_step),
        StepIdx::ZERO,
    );
    assert_eq!(result, Ok(vb_core::EngineSignal::Continue));
    match *run
        .read_slot(output)
        .ok()
        .unwrap_or_else(|| panic!("must read"))
    {
        SlotValue::List(id) => {
            let items = store.list(id).ok().unwrap_or_else(|| panic!("must read"));
            assert_eq!(items.len(), 3);
            assert_eq!(items.get(0), Some(&SlotValue::I64(10)));
            assert_eq!(items.get(1), Some(&SlotValue::I64(20)));
            assert_eq!(items.get(2), Some(&SlotValue::I64(30)));
        }
        other => {
            assert_eq!(other, SlotValue::I64(0));
        }
    }
}

#[test]
fn phase23_join_produces_list_in_output_slot() {
    let mut run = fresh_frame();
    let mut store = ValueStore::new();
    let accumulator = SlotIdx::new(0);
    let output = SlotIdx::new(1);
    let next_step = StepIdx::new(5);
    list_in_slot(&mut run, &mut store, accumulator, vec![SlotValue::I64(7)]);
    assert_eq!(run.write_slot(output, SlotValue::I64(8)), Ok(()));
    assert!(run.add_parallel_in_flight(2).is_ok());
    let result = together_join(
        &mut run,
        &mut store,
        2,
        accumulator,
        Some(output),
        Some(next_step),
        StepIdx::ZERO,
    );
    assert_eq!(result, Ok(vb_core::EngineSignal::Continue));
    let final_val = *run
        .read_slot(output)
        .ok()
        .unwrap_or_else(|| panic!("must read"));
    assert!(matches!(final_val, SlotValue::List(_)));
}

#[test]
fn phase23_join_merges_taint_from_accumulator_and_output() {
    let mut run = fresh_frame();
    let mut store = ValueStore::new();
    let accumulator = SlotIdx::new(0);
    let output = SlotIdx::new(1);
    let next_step = StepIdx::new(5);
    list_in_slot(&mut run, &mut store, accumulator, vec![SlotValue::I64(10)]);
    assert_eq!(
        run.write_slot_with_taint(accumulator, SlotValue::I64(10), Taint::DerivedFromSecret),
        Ok(())
    );
    let list_id = store
        .insert_list(vec![SlotValue::I64(10)].into_boxed_slice())
        .ok()
        .unwrap_or_else(|| panic!("insert"));
    assert_eq!(
        run.write_slot_with_taint(
            accumulator,
            SlotValue::List(list_id),
            Taint::DerivedFromSecret,
        ),
        Ok(())
    );
    assert_eq!(
        run.write_slot_with_taint(output, SlotValue::I64(20), Taint::Secret),
        Ok(())
    );
    assert!(run.add_parallel_in_flight(2).is_ok());
    let result = together_join(
        &mut run,
        &mut store,
        2,
        accumulator,
        Some(output),
        Some(next_step),
        StepIdx::ZERO,
    );
    assert_eq!(result, Ok(vb_core::EngineSignal::Continue));
    let out_taint = run
        .read_taint(output)
        .ok()
        .unwrap_or_else(|| panic!("must read"));
    assert_eq!(out_taint, Taint::Secret);
}

#[test]
fn phase23_branch_failure_when_accumulator_corrupted_propagates_error() {
    let mut run = fresh_frame();
    let mut store = ValueStore::new();
    let accumulator = SlotIdx::new(0);
    let output = SlotIdx::new(1);
    assert_eq!(run.write_slot(accumulator, SlotValue::Bool(false)), Ok(()));
    assert_eq!(run.write_slot(output, SlotValue::I64(42)), Ok(()));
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
            assert_eq!(expected, "list");
            assert_eq!(found, "boolean");
        }
        other => {
            assert_eq!(other, Ok(vb_core::EngineSignal::Continue));
        }
    }
}

#[test]
fn phase23_branch_failure_preserves_existing_accumulator_state() {
    let mut run = fresh_frame();
    let mut store = ValueStore::new();
    let accumulator = SlotIdx::new(0);
    let output = SlotIdx::new(1);
    list_in_slot(&mut run, &mut store, accumulator, vec![SlotValue::I64(10)]);
    assert_eq!(run.write_slot(output, SlotValue::Bool(false)), Ok(()));
    assert_eq!(run.write_slot(accumulator, SlotValue::Bool(false)), Ok(()));
    let result = together_branch(
        &mut run,
        &mut store,
        1,
        StepIdx::new(3),
        StepIdx::new(4),
        accumulator,
        Some(output),
    );
    assert!(result.is_err());
    let output_val = *run
        .read_slot(output)
        .ok()
        .unwrap_or_else(|| panic!("must read"));
    assert_eq!(output_val, SlotValue::Bool(false));
}

#[test]
fn phase23_join_failure_when_output_slot_missing() {
    let mut run = fresh_frame();
    let mut store = ValueStore::new();
    let accumulator = SlotIdx::new(0);
    list_in_slot(&mut run, &mut store, accumulator, vec![SlotValue::I64(10)]);
    assert!(run.add_parallel_in_flight(1).is_ok());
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
            assert_eq!(step, StepIdx::ZERO);
        }
        other => {
            assert_eq!(other, Ok(vb_core::EngineSignal::Continue));
        }
    }
}

#[test]
fn phase23_start_failure_when_branches_empty() {
    let mut run = fresh_frame();
    let mut store = ValueStore::new();
    let output = SlotIdx::new(0);
    let result = together_start(&mut run, &mut store, &[], StepIdx::new(2), Some(output));
    match result {
        Err(EngineError::InvalidCompiledWorkflow { reason }) => {
            assert_eq!(reason, "together_start requires at least one branch");
        }
        other => {
            assert_eq!(other, Ok(vb_core::EngineSignal::Continue));
        }
    }
}

#[test]
fn phase23_partial_failure_first_branch_succeeds_second_corrupt_accumulator() {
    let mut run = fresh_frame();
    let mut store = ValueStore::new();
    let accumulator = SlotIdx::new(0);
    let output = SlotIdx::new(1);
    let entry = StepIdx::new(5);

    list_in_slot(&mut run, &mut store, accumulator, vec![]);
    let result0 = together_branch(
        &mut run,
        &mut store,
        0,
        entry,
        StepIdx::new(6),
        accumulator,
        Some(output),
    );
    assert_eq!(result0, Ok(vb_core::EngineSignal::Continue));

    assert_eq!(run.write_slot(output, SlotValue::I64(10)), Ok(()));

    let result1 = together_branch(
        &mut run,
        &mut store,
        1,
        entry,
        StepIdx::new(6),
        accumulator,
        Some(output),
    );
    assert_eq!(result1, Ok(vb_core::EngineSignal::Continue));

    match *run
        .read_slot(accumulator)
        .ok()
        .unwrap_or_else(|| panic!("must read"))
    {
        SlotValue::List(id) => {
            let items = store.list(id).ok().unwrap_or_else(|| panic!("must read"));
            assert_eq!(items.len(), 1);
            assert_eq!(items.get(0), Some(&SlotValue::I64(10)));
        }
        other => {
            assert_eq!(other, SlotValue::I64(0));
        }
    }

    assert_eq!(run.write_slot(output, SlotValue::I64(20)), Ok(()));

    assert_eq!(run.write_slot(accumulator, SlotValue::Bool(false)), Ok(()));

    let result2 = together_branch(
        &mut run,
        &mut store,
        2,
        entry,
        StepIdx::new(6),
        accumulator,
        Some(output),
    );
    assert!(result2.is_err());
    match result2 {
        Err(EngineError::TypeMismatch { expected, found }) => {
            assert_eq!(expected, "list");
            assert_eq!(found, "boolean");
        }
        other => {
            assert_eq!(other, Ok(vb_core::EngineSignal::Continue));
        }
    }
}

#[test]
fn phase23_partial_failure_output_preserved_after_branch_error() {
    let mut run = fresh_frame();
    let mut store = ValueStore::new();
    let accumulator = SlotIdx::new(0);
    let output = SlotIdx::new(1);

    list_in_slot(&mut run, &mut store, accumulator, vec![]);
    assert_eq!(run.write_slot(output, SlotValue::Null), Ok(()));

    let result = together_branch(
        &mut run,
        &mut store,
        1,
        StepIdx::new(3),
        StepIdx::new(4),
        accumulator,
        Some(output),
    );
    assert_eq!(result, Ok(vb_core::EngineSignal::Continue));

    assert_eq!(run.write_slot(accumulator, SlotValue::I64(999)), Ok(()));

    let fail_result = together_branch(
        &mut run,
        &mut store,
        2,
        StepIdx::new(3),
        StepIdx::new(4),
        accumulator,
        Some(output),
    );
    assert!(fail_result.is_err());

    let output_val = *run
        .read_slot(output)
        .ok()
        .unwrap_or_else(|| panic!("must read"));
    assert_eq!(output_val, SlotValue::Null);
}

#[test]
fn phase23_join_with_single_branch_collects_one_result() {
    let mut run = fresh_frame();
    let mut store = ValueStore::new();
    let accumulator = SlotIdx::new(0);
    let output = SlotIdx::new(1);
    let next_step = StepIdx::new(5);
    list_in_slot(&mut run, &mut store, accumulator, vec![]);
    assert_eq!(run.write_slot(output, SlotValue::I64(42)), Ok(()));
    assert!(run.add_parallel_in_flight(1).is_ok());
    let result = together_join(
        &mut run,
        &mut store,
        1,
        accumulator,
        Some(output),
        Some(next_step),
        StepIdx::ZERO,
    );
    assert_eq!(result, Ok(vb_core::EngineSignal::Continue));
    match *run
        .read_slot(output)
        .ok()
        .unwrap_or_else(|| panic!("must read"))
    {
        SlotValue::List(id) => {
            let items = store.list(id).ok().unwrap_or_else(|| panic!("must read"));
            assert_eq!(items.len(), 1);
            assert_eq!(items.get(0), Some(&SlotValue::I64(42)));
        }
        other => {
            assert_eq!(other, SlotValue::I64(0));
        }
    }
}

#[test]
fn phase23_taint_propagation_across_branches() {
    let mut run = fresh_frame();
    let mut store = ValueStore::new();
    let accumulator = SlotIdx::new(0);
    let output = SlotIdx::new(1);
    let entry = StepIdx::new(5);

    list_in_slot(&mut run, &mut store, accumulator, vec![]);
    assert_eq!(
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
    assert_eq!(result, Ok(vb_core::EngineSignal::Continue));
    let acc_taint = run
        .read_taint(accumulator)
        .ok()
        .unwrap_or_else(|| panic!("must read"));
    assert_eq!(acc_taint, Taint::Secret);
}

#[test]
fn phase23_start_creates_empty_list_output_even_with_multiple_branches() {
    let mut run = fresh_frame_with(8, 2);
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
    assert_eq!(result, Ok(vb_core::EngineSignal::Continue));
    match *run
        .read_slot(output)
        .ok()
        .unwrap_or_else(|| panic!("must read"))
    {
        SlotValue::List(id) => {
            let items = store.list(id).ok().unwrap_or_else(|| panic!("must read"));
            assert_eq!(items.len(), 0);
        }
        other => {
            assert_eq!(other, SlotValue::I64(0));
        }
    }
}

#[test]
fn phase23_join_preserves_order_of_branch_results() {
    let mut run = fresh_frame();
    let mut store = ValueStore::new();
    let accumulator = SlotIdx::new(0);
    let output = SlotIdx::new(1);
    let next_step = StepIdx::new(5);
    list_in_slot(
        &mut run,
        &mut store,
        accumulator,
        vec![SlotValue::I64(1), SlotValue::I64(2), SlotValue::I64(3)],
    );
    assert_eq!(run.write_slot(output, SlotValue::I64(4)), Ok(()));
    assert!(run.add_parallel_in_flight(4).is_ok());
    let result = together_join(
        &mut run,
        &mut store,
        4,
        accumulator,
        Some(output),
        Some(next_step),
        StepIdx::ZERO,
    );
    assert_eq!(result, Ok(vb_core::EngineSignal::Continue));
    match *run
        .read_slot(output)
        .ok()
        .unwrap_or_else(|| panic!("must read"))
    {
        SlotValue::List(id) => {
            let items = store.list(id).ok().unwrap_or_else(|| panic!("must read"));
            assert_eq!(items.len(), 4);
            assert_eq!(items.get(0), Some(&SlotValue::I64(1)));
            assert_eq!(items.get(1), Some(&SlotValue::I64(2)));
            assert_eq!(items.get(2), Some(&SlotValue::I64(3)));
            assert_eq!(items.get(3), Some(&SlotValue::I64(4)));
        }
        other => {
            assert_eq!(other, SlotValue::I64(0));
        }
    }
}
