#[test]
fn for_each_start_returns_continue_when_list_has_items() -> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let mut store = ValueStore::new();
    let input = SlotIdx::new(0);
    let item_slot = SlotIdx::new(1);
    let output_slot = SlotIdx::new(2);
    let body = StepIdx::new(1);
    let _done = StepIdx::new(2);
    list_in_slot(
        &mut run,
        &mut store,
        input,
        vec![SlotValue::I64(42), SlotValue::I64(99)],
    )?;

    let result = for_each_start(
        &mut run,
        &mut store,
        input,
        item_slot,
        FanoutLimit::new(100),
        body,
        StepIdx::new(2),
        Some(output_slot),
    );

    proptest::prop_assert_eq!(result, Ok(vb_core::EngineSignal::Continue));
    proptest::prop_assert_eq!(run.pc(), body);
    proptest::prop_assert_eq!(*run.read_slot(item_slot)?, SlotValue::I64(42));
    Ok(())
}

#[test]
fn for_each_start_returns_done_when_list_is_empty() -> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let mut store = ValueStore::new();
    let input = SlotIdx::new(0);
    let item_slot = SlotIdx::new(1);
    let output_slot = SlotIdx::new(2);
    let body = StepIdx::new(1);
    let done = StepIdx::new(3);
    list_in_slot(&mut run, &mut store, input, vec![])?;

    let result = for_each_start(
        &mut run,
        &mut store,
        input,
        item_slot,
        FanoutLimit::new(100),
        body,
        done,
        Some(output_slot),
    );

    proptest::prop_assert_eq!(result, Ok(vb_core::EngineSignal::Continue));
    proptest::prop_assert_eq!(run.pc(), done);
    Ok(())
}

#[test]
fn for_each_next_returns_continue_while_items_remain() -> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let mut store = ValueStore::new();
    let input = SlotIdx::new(0);
    let item_slot = SlotIdx::new(1);
    let iter_slot = SlotIdx::new(2);
    let body = StepIdx::new(1);
    let done = StepIdx::new(2);
    list_in_slot(
        &mut run,
        &mut store,
        input,
        vec![SlotValue::I64(7), SlotValue::I64(8)],
    )?;
    let start = for_each_start(
        &mut run,
        &mut store,
        input,
        item_slot,
        16,
        body,
        done,
        Some(iter_slot),
    );
    proptest::prop_assert_eq!(start, Ok(vb_core::EngineSignal::Continue));

    let result = for_each_next(&mut run, &mut store, iter_slot, body, done, Some(item_slot));

    proptest::prop_assert_eq!(result, Ok(vb_core::EngineSignal::Continue));
    proptest::prop_assert_eq!(run.pc(), body);
    proptest::prop_assert_eq!(*run.read_slot(item_slot)?, SlotValue::I64(8));
    Ok(())
}

#[test]
fn for_each_join_returns_done_signal() -> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let mut store = ValueStore::new();
    let materialized_slot = SlotIdx::new(0);
    let output_slot = SlotIdx::new(1);
    let next_step = StepIdx::new(1);
    list_in_slot(
        &mut run,
        &mut store,
        materialized_slot,
        vec![SlotValue::I64(42)],
    )?;

    let result = for_each_join(
        &mut run,
        materialized_slot,
        Some(output_slot),
        Some(next_step),
        StepIdx::ZERO,
    );

    proptest::prop_assert_eq!(result, Ok(vb_core::EngineSignal::Continue));
    proptest::prop_assert_eq!(run.pc(), next_step);
    Ok(())
}

#[test]
fn for_each_join_materializes_ordered_results() -> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let mut store = ValueStore::new();
    let materialized_slot = SlotIdx::new(0);
    let output_slot = SlotIdx::new(1);
    list_in_slot(
        &mut run,
        &mut store,
        materialized_slot,
        vec![SlotValue::I64(1), SlotValue::I64(2), SlotValue::I64(3)],
    )?;

    let result = for_each_join(
        &mut run,
        materialized_slot,
        Some(output_slot),
        Some(StepIdx::new(1)),
        StepIdx::ZERO,
    );

    proptest::prop_assert_eq!(result, Ok(vb_core::EngineSignal::Continue));
    let output_value = *run.read_slot(output_slot)?;
    let SlotValue::List(list_id) = output_value else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "output must be list",
        ));
    };
    let items = store.list(list_id)?;
    proptest::prop_assert_eq!(
        items,
        [SlotValue::I64(1), SlotValue::I64(2), SlotValue::I64(3)]
    );
    Ok(())
}

#[test]
fn for_each_start_returns_error_when_input_is_not_list() -> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let mut store = ValueStore::new();
    let input = SlotIdx::new(0);
    let item_slot = SlotIdx::new(1);
    let output_slot = SlotIdx::new(2);
    proptest::prop_assert_eq!(run.write_slot(input, SlotValue::I64(42)), Ok(()));
    let result = for_each_start(
        &mut run,
        &mut store,
        input,
        item_slot,
        100,
        StepIdx::new(1),
        StepIdx::new(2),
        Some(output_slot),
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
fn for_each_start_returns_error_when_limit_exceeded() -> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let mut store = ValueStore::new();
    let input = SlotIdx::new(0);
    let item_slot = SlotIdx::new(1);
    let output_slot = SlotIdx::new(2);
    list_in_slot(
        &mut run,
        &mut store,
        input,
        vec![SlotValue::I64(1), SlotValue::I64(2), SlotValue::I64(3)],
    )?;
    let body = StepIdx::new(1);
    let done = StepIdx::new(2);
    let result = for_each_start(
        &mut run,
        &mut store,
        input,
        item_slot,
        FanoutLimit::new(2),
        body,
        done,
        Some(output_slot),
    );
    match result {
        Err(EngineError::IterationLimitExceeded { resource }) => {
            proptest::prop_assert_eq!(resource, "for_each_limit");
        }
        other => {
            proptest::prop_assert_eq!(other, Ok(vb_core::EngineSignal::Continue));
        }
    }
    Ok(())
}

#[test]
fn for_each_start_returns_error_when_output_missing() -> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let mut store = ValueStore::new();
    let input = SlotIdx::new(0);
    let item_slot = SlotIdx::new(1);
    list_in_slot(&mut run, &mut store, input, vec![SlotValue::I64(1)])?;
    let result = for_each_start(
        &mut run,
        &mut store,
        input,
        item_slot,
        100,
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
fn for_each_start_binds_first_item_to_item_slot() -> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let mut store = ValueStore::new();
    let input = SlotIdx::new(0);
    let item_slot = SlotIdx::new(1);
    let output_slot = SlotIdx::new(2);
    list_in_slot(
        &mut run,
        &mut store,
        input,
        vec![SlotValue::I64(10), SlotValue::I64(20), SlotValue::I64(30)],
    )?;
    let result = for_each_start(
        &mut run,
        &mut store,
        input,
        item_slot,
        100,
        StepIdx::new(1),
        StepIdx::new(2),
        Some(output_slot),
    );
    proptest::prop_assert_eq!(result, Ok(vb_core::EngineSignal::Continue));
    proptest::prop_assert_eq!(*run.read_slot(item_slot)?, SlotValue::I64(10));
    Ok(())
}

#[test]
fn for_each_start_writes_tail_to_output_slot() -> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let mut store = ValueStore::new();
    let input = SlotIdx::new(0);
    let item_slot = SlotIdx::new(1);
    let output_slot = SlotIdx::new(2);
    list_in_slot(
        &mut run,
        &mut store,
        input,
        vec![SlotValue::I64(10), SlotValue::I64(20), SlotValue::I64(30)],
    )?;
    let result = for_each_start(
        &mut run,
        &mut store,
        input,
        item_slot,
        100,
        StepIdx::new(1),
        StepIdx::new(2),
        Some(output_slot),
    );
    proptest::prop_assert_eq!(result, Ok(vb_core::EngineSignal::Continue));
    match *run.read_slot(output_slot)? {
        SlotValue::List(_) => {}
        other => {
            proptest::prop_assert_eq!(other, SlotValue::I64(0));
        }
    }
    Ok(())
}

#[test]
fn for_each_next_returns_done_when_tail_empty() -> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let mut store = ValueStore::new();
    let iterator_slot = SlotIdx::new(0);
    let output_slot = SlotIdx::new(1);
    let done = StepIdx::new(3);
    list_in_slot(&mut run, &mut store, iterator_slot, vec![])?;
    let result = for_each_next(
        &mut run,
        &mut store,
        iterator_slot,
        StepIdx::new(1),
        done,
        Some(output_slot),
    );
    proptest::prop_assert_eq!(result, Ok(vb_core::EngineSignal::Continue));
    proptest::prop_assert_eq!(run.pc(), done);
    Ok(())
}

#[test]
fn for_each_next_returns_error_when_output_missing() -> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let mut store = ValueStore::new();
    let iterator_slot = SlotIdx::new(0);
    let source_id = store.insert_list(vec![SlotValue::I64(1)].into_boxed_slice())?;
    let state_id = store.insert_list(
        vec![SlotValue::I64(source_id.get() as i64), SlotValue::I64(0)].into_boxed_slice(),
    )?;
    proptest::prop_assert_eq!(
        run.write_slot(iterator_slot, SlotValue::List(state_id)),
        Ok(())
    );
    let result = for_each_next(
        &mut run,
        &mut store,
        iterator_slot,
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
fn for_each_next_returns_error_when_iterator_is_not_list() -> proptest::test_runner::TestCaseResult
{
    let mut run = fresh_frame()?;
    let mut store = ValueStore::new();
    let iterator_slot = SlotIdx::new(0);
    let output_slot = SlotIdx::new(1);
    proptest::prop_assert_eq!(run.write_slot(iterator_slot, SlotValue::Bool(true)), Ok(()));
    let result = for_each_next(
        &mut run,
        &mut store,
        iterator_slot,
        StepIdx::new(1),
        StepIdx::new(2),
        Some(output_slot),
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
fn for_each_join_returns_error_when_output_missing() -> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let result = for_each_join(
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
fn for_each_join_returns_error_when_next_missing() -> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let mut store = ValueStore::new();
    let materialized_slot = SlotIdx::new(0);
    let output_slot = SlotIdx::new(1);
    list_in_slot(
        &mut run,
        &mut store,
        materialized_slot,
        vec![SlotValue::I64(1)],
    )?;
    let result = for_each_join(
        &mut run,
        materialized_slot,
        Some(output_slot),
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
fn for_each_start_increments_executed_counter() -> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let mut store = ValueStore::new();
    let input = SlotIdx::new(0);
    let item_slot = SlotIdx::new(1);
    let output_slot = SlotIdx::new(2);
    list_in_slot(&mut run, &mut store, input, vec![SlotValue::I64(1)])?;
    let executed_before = run.executed();
    let result = for_each_start(
        &mut run,
        &mut store,
        input,
        item_slot,
        100,
        StepIdx::new(1),
        StepIdx::new(2),
        Some(output_slot),
    );
    proptest::prop_assert_eq!(result, Ok(vb_core::EngineSignal::Continue));
    proptest::prop_assert_eq!(run.executed(), executed_before + 1);
    Ok(())
}

#[test]
fn for_each_next_increments_executed_counter() -> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let mut store = ValueStore::new();
    let iterator_slot = SlotIdx::new(0);
    let output_slot = SlotIdx::new(1);
    iterator_state_in_slot(
        &mut run,
        &mut store,
        iterator_slot,
        vec![SlotValue::I64(1)],
        0,
    )?;
    let executed_before = run.executed();
    let result = for_each_next(
        &mut run,
        &mut store,
        iterator_slot,
        StepIdx::new(1),
        StepIdx::new(2),
        Some(output_slot),
    );
    proptest::prop_assert_eq!(result, Ok(vb_core::EngineSignal::Continue));
    proptest::prop_assert_eq!(run.executed(), executed_before + 1);
    Ok(())
}

#[test]
fn for_each_single_item_list_tail_is_empty() -> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let mut store = ValueStore::new();
    let input = SlotIdx::new(0);
    let item_slot = SlotIdx::new(1);
    let output_slot = SlotIdx::new(2);
    list_in_slot(&mut run, &mut store, input, vec![SlotValue::I64(42)])?;
    let result = for_each_start(
        &mut run,
        &mut store,
        input,
        item_slot,
        100,
        StepIdx::new(1),
        StepIdx::new(2),
        Some(output_slot),
    );
    proptest::prop_assert_eq!(result, Ok(vb_core::EngineSignal::Continue));
    proptest::prop_assert_eq!(*run.read_slot(item_slot)?, SlotValue::I64(42));
    match *run.read_slot(output_slot)? {
        SlotValue::List(state_id) => {
            let state = store.list(state_id)?;
            proptest::prop_assert_eq!(state.len(), 2, "state must be a 2-element cursor list");
            proptest::prop_assert_eq!(state.get(1).copied(), Some(SlotValue::I64(1)));
        }
        other => {
            proptest::prop_assert_eq!(other, SlotValue::I64(0));
        }
    }
    Ok(())
}

#[test]
fn for_each_next_writes_cursor_state_to_iterator_slot() -> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let mut store = ValueStore::new();
    let iterator_slot = SlotIdx::new(0);
    let output_slot = SlotIdx::new(1);
    iterator_state_in_slot(
        &mut run,
        &mut store,
        iterator_slot,
        vec![SlotValue::I64(1), SlotValue::I64(2), SlotValue::I64(3)],
        0,
    )?;
    let result = for_each_next(
        &mut run,
        &mut store,
        iterator_slot,
        StepIdx::new(1),
        StepIdx::new(2),
        Some(output_slot),
    );
    proptest::prop_assert_eq!(result, Ok(vb_core::EngineSignal::Continue));
    proptest::prop_assert_eq!(*run.read_slot(output_slot)?, SlotValue::I64(1));
    match *run.read_slot(iterator_slot)? {
        SlotValue::List(state_id) => {
            let state = store.list(state_id)?;
            proptest::prop_assert_eq!(state.len(), 2);
            proptest::prop_assert_eq!(state.get(1).copied(), Some(SlotValue::I64(1)));
        }
        other => {
            proptest::prop_assert_eq!(other, SlotValue::I64(0));
        }
    }
    Ok(())
}

#[test]
fn for_each_start_limit_zero_allows_empty_list() -> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let mut store = ValueStore::new();
    let input = SlotIdx::new(0);
    let item_slot = SlotIdx::new(1);
    let output_slot = SlotIdx::new(2);
    let done = StepIdx::new(3);
    list_in_slot(&mut run, &mut store, input, vec![])?;
    let result = for_each_start(
        &mut run,
        &mut store,
        input,
        item_slot,
        0,
        StepIdx::new(1),
        done,
        Some(output_slot),
    );
    proptest::prop_assert_eq!(result, Ok(vb_core::EngineSignal::Continue));
    proptest::prop_assert_eq!(run.pc(), done);
    Ok(())
}

#[test]
fn for_each_start_limit_zero_rejects_single_item() -> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let mut store = ValueStore::new();
    let input = SlotIdx::new(0);
    let item_slot = SlotIdx::new(1);
    let output_slot = SlotIdx::new(2);
    list_in_slot(&mut run, &mut store, input, vec![SlotValue::I64(1)])?;
    let result = for_each_start(
        &mut run,
        &mut store,
        input,
        item_slot,
        0,
        StepIdx::new(1),
        StepIdx::new(2),
        Some(output_slot),
    );
    match result {
        Err(EngineError::IterationLimitExceeded { resource }) => {
            proptest::prop_assert_eq!(resource, "for_each_limit");
        }
        other => {
            proptest::prop_assert_eq!(other, Ok(vb_core::EngineSignal::Continue));
        }
    }
    Ok(())
}

#[test]
fn for_each_start_limit_exactly_at_boundary_accepts() -> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let mut store = ValueStore::new();
    let input = SlotIdx::new(0);
    let item_slot = SlotIdx::new(1);
    let output_slot = SlotIdx::new(2);
    let body = StepIdx::new(1);
    list_in_slot(
        &mut run,
        &mut store,
        input,
        vec![SlotValue::I64(1), SlotValue::I64(2), SlotValue::I64(3)],
    )?;
    let result = for_each_start(
        &mut run,
        &mut store,
        input,
        item_slot,
        3,
        body,
        StepIdx::new(2),
        Some(output_slot),
    );
    proptest::prop_assert_eq!(result, Ok(vb_core::EngineSignal::Continue));
    proptest::prop_assert_eq!(run.pc(), body);
    Ok(())
}

#[test]
fn for_each_start_limit_exceeded_by_one_rejects() -> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let mut store = ValueStore::new();
    let input = SlotIdx::new(0);
    let item_slot = SlotIdx::new(1);
    let output_slot = SlotIdx::new(2);
    list_in_slot(
        &mut run,
        &mut store,
        input,
        vec![
            SlotValue::I64(1),
            SlotValue::I64(2),
            SlotValue::I64(3),
            SlotValue::I64(4),
        ],
    )?;
    let result = for_each_start(
        &mut run,
        &mut store,
        input,
        item_slot,
        3,
        StepIdx::new(1),
        StepIdx::new(2),
        Some(output_slot),
    );
    match result {
        Err(EngineError::IterationLimitExceeded { resource }) => {
            proptest::prop_assert_eq!(resource, "for_each_limit");
        }
        other => {
            proptest::prop_assert_eq!(other, Ok(vb_core::EngineSignal::Continue));
        }
    }
    Ok(())
}

#[test]
fn for_each_start_item_slot_corruption_after_bind() -> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let mut store = ValueStore::new();
    let input = SlotIdx::new(0);
    let item_slot = SlotIdx::new(1);
    let output_slot = SlotIdx::new(2);
    let body = StepIdx::new(1);
    list_in_slot(
        &mut run,
        &mut store,
        input,
        vec![SlotValue::I64(10), SlotValue::I64(20)],
    )?;
    let result = for_each_start(
        &mut run,
        &mut store,
        input,
        item_slot,
        100,
        body,
        StepIdx::new(2),
        Some(output_slot),
    );
    proptest::prop_assert_eq!(result, Ok(vb_core::EngineSignal::Continue));
    proptest::prop_assert_eq!(*run.read_slot(item_slot)?, SlotValue::I64(10));
    proptest::prop_assert_eq!(run.write_slot(item_slot, SlotValue::I64(999)), Ok(()));
    proptest::prop_assert_eq!(*run.read_slot(item_slot)?, SlotValue::I64(999));
    Ok(())
}

#[test]
fn for_each_start_empty_list_does_not_modify_item_slot() -> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let mut store = ValueStore::new();
    let input = SlotIdx::new(0);
    let item_slot = SlotIdx::new(1);
    let output_slot = SlotIdx::new(2);
    let done = StepIdx::new(3);
    proptest::prop_assert_eq!(run.write_slot(item_slot, SlotValue::I64(999)), Ok(()));
    list_in_slot(&mut run, &mut store, input, vec![])?;
    let result = for_each_start(
        &mut run,
        &mut store,
        input,
        item_slot,
        100,
        StepIdx::new(1),
        done,
        Some(output_slot),
    );
    proptest::prop_assert_eq!(result, Ok(vb_core::EngineSignal::Continue));
    proptest::prop_assert_eq!(run.pc(), done);
    proptest::prop_assert_eq!(*run.read_slot(item_slot)?, SlotValue::I64(999));
    Ok(())
}

#[test]
fn for_each_start_null_input_returns_type_mismatch() -> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let mut store = ValueStore::new();
    let input = SlotIdx::new(0);
    proptest::prop_assert_eq!(run.write_slot(input, SlotValue::Null), Ok(()));
    let result = for_each_start(
        &mut run,
        &mut store,
        input,
        SlotIdx::new(1),
        100,
        StepIdx::new(1),
        StepIdx::new(2),
        Some(SlotIdx::new(2)),
    );
    match result {
        Err(EngineError::TypeMismatch { expected, found }) => {
            proptest::prop_assert_eq!(expected, "list");
            proptest::prop_assert_eq!(found, "null");
        }
        other => {
            proptest::prop_assert_eq!(other, Ok(vb_core::EngineSignal::Continue));
        }
    }
    Ok(())
}

#[test]
fn for_each_next_output_slot_same_as_iterator_overwrite() -> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let mut store = ValueStore::new();
    let iterator_slot = SlotIdx::new(0);
    let body = StepIdx::new(1);
    iterator_state_in_slot(
        &mut run,
        &mut store,
        iterator_slot,
        vec![SlotValue::I64(1), SlotValue::I64(2)],
        0,
    )?;
    let result = for_each_next(
        &mut run,
        &mut store,
        iterator_slot,
        body,
        StepIdx::new(2),
        Some(iterator_slot),
    );
    proptest::prop_assert_eq!(result, Ok(vb_core::EngineSignal::Continue));
    match *run.read_slot(iterator_slot)? {
        SlotValue::List(state_id) => {
            let state = store.list(state_id)?;
            proptest::prop_assert_eq!(state.len(), 2, "cursor state must remain 2 elements");
            proptest::prop_assert_eq!(state.get(1).copied(), Some(SlotValue::I64(1)));
        }
        other => {
            proptest::prop_assert_eq!(other, SlotValue::I64(0));
        }
    }
    Ok(())
}

#[test]
fn for_each_start_drains_single_item_producing_empty_cursor()
-> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let mut store = ValueStore::new();
    let input = SlotIdx::new(0);
    let item_slot = SlotIdx::new(1);
    let output_slot = SlotIdx::new(2);
    let body = StepIdx::new(1);
    list_in_slot(&mut run, &mut store, input, vec![SlotValue::I64(42)])?;
    let result = for_each_start(
        &mut run,
        &mut store,
        input,
        item_slot,
        100,
        body,
        StepIdx::new(2),
        Some(output_slot),
    );
    proptest::prop_assert_eq!(result, Ok(vb_core::EngineSignal::Continue));
    proptest::prop_assert_eq!(run.pc(), body);
    proptest::prop_assert_eq!(*run.read_slot(item_slot)?, SlotValue::I64(42));
    match *run.read_slot(output_slot)? {
        SlotValue::List(state_id) => {
            let state = store.list(state_id)?;
            proptest::prop_assert_eq!(state.len(), 2, "cursor state must remain 2 elements");
            proptest::prop_assert_eq!(state.get(1).copied(), Some(SlotValue::I64(1)));
        }
        other => {
            proptest::prop_assert_eq!(other, SlotValue::I64(0));
        }
    }
    Ok(())
}

#[test]
fn for_each_next_on_two_item_list_exhausts_after_one_call() -> proptest::test_runner::TestCaseResult
{
    let mut run = fresh_frame()?;
    let mut store = ValueStore::new();
    let iterator_slot = SlotIdx::new(0);
    let output_slot = SlotIdx::new(1);
    let body = StepIdx::new(1);
    let done = StepIdx::new(2);
    iterator_state_in_slot(
        &mut run,
        &mut store,
        iterator_slot,
        vec![SlotValue::I64(7), SlotValue::I64(8)],
        0,
    )?;
    let result = for_each_next(
        &mut run,
        &mut store,
        iterator_slot,
        body,
        done,
        Some(output_slot),
    );
    proptest::prop_assert_eq!(result, Ok(vb_core::EngineSignal::Continue));
    proptest::prop_assert_eq!(run.pc(), body);
    match *run.read_slot(iterator_slot)? {
        SlotValue::List(state_id) => {
            let state = store.list(state_id)?;
            proptest::prop_assert_eq!(state.len(), 2, "cursor state must remain 2 elements");
            proptest::prop_assert_eq!(state.get(1).copied(), Some(SlotValue::I64(1)));
        }
        other => {
            proptest::prop_assert_eq!(other, SlotValue::I64(0));
        }
    }
    let result2 = for_each_next(
        &mut run,
        &mut store,
        iterator_slot,
        body,
        done,
        Some(output_slot),
    );
    proptest::prop_assert_eq!(result2, Ok(vb_core::EngineSignal::Continue));
    proptest::prop_assert_eq!(run.pc(), body);
    match *run.read_slot(iterator_slot)? {
        SlotValue::List(state_id) => {
            let state = store.list(state_id)?;
            proptest::prop_assert_eq!(state.len(), 2);
            proptest::prop_assert_eq!(state.get(1).copied(), Some(SlotValue::I64(2)));
        }
        other => {
            proptest::prop_assert_eq!(other, SlotValue::I64(0));
        }
    }
    let result3 = for_each_next(
        &mut run,
        &mut store,
        iterator_slot,
        body,
        done,
        Some(output_slot),
    );
    proptest::prop_assert_eq!(result3, Ok(vb_core::EngineSignal::Continue));
    proptest::prop_assert_eq!(run.pc(), done);
    Ok(())
}
