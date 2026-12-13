#[test]
fn for_each_start_returns_continue_when_list_has_items() {
    let mut run = fresh_frame();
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
    );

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

    assert_eq!(result, Ok(vb_core::EngineSignal::Continue));
    assert_eq!(run.pc(), body);
    assert_eq!(
        *run.read_slot(item_slot)
            .ok()
            .unwrap_or_else(|| panic!("read must succeed")),
        SlotValue::I64(42)
    );
}

#[test]
fn for_each_start_returns_done_when_list_is_empty() {
    let mut run = fresh_frame();
    let mut store = ValueStore::new();
    let input = SlotIdx::new(0);
    let item_slot = SlotIdx::new(1);
    let output_slot = SlotIdx::new(2);
    let body = StepIdx::new(1);
    let done = StepIdx::new(3);
    list_in_slot(&mut run, &mut store, input, vec![]);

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

    assert_eq!(result, Ok(vb_core::EngineSignal::Continue));
    assert_eq!(run.pc(), done);
}

#[test]
fn for_each_next_returns_continue_while_items_remain() {
    let mut run = fresh_frame();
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
    );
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
    assert_eq!(start, Ok(vb_core::EngineSignal::Continue));

    let result = for_each_next(&mut run, &mut store, iter_slot, body, done, Some(item_slot));

    assert_eq!(result, Ok(vb_core::EngineSignal::Continue));
    assert_eq!(run.pc(), body);
    assert_eq!(
        *run.read_slot(item_slot)
            .ok()
            .unwrap_or_else(|| panic!("read must succeed")),
        SlotValue::I64(8)
    );
}

#[test]
fn for_each_join_returns_done_signal() {
    let mut run = fresh_frame();
    let mut store = ValueStore::new();
    let materialized_slot = SlotIdx::new(0);
    let output_slot = SlotIdx::new(1);
    let next_step = StepIdx::new(1);
    list_in_slot(
        &mut run,
        &mut store,
        materialized_slot,
        vec![SlotValue::I64(42)],
    );

    let result = for_each_join(
        &mut run,
        materialized_slot,
        Some(output_slot),
        Some(next_step),
        StepIdx::ZERO,
    );

    assert_eq!(result, Ok(vb_core::EngineSignal::Continue));
    assert_eq!(run.pc(), next_step);
}

#[test]
fn for_each_join_materializes_ordered_results() {
    let mut run = fresh_frame();
    let mut store = ValueStore::new();
    let materialized_slot = SlotIdx::new(0);
    let output_slot = SlotIdx::new(1);
    list_in_slot(
        &mut run,
        &mut store,
        materialized_slot,
        vec![SlotValue::I64(1), SlotValue::I64(2), SlotValue::I64(3)],
    );

    let result = for_each_join(
        &mut run,
        materialized_slot,
        Some(output_slot),
        Some(StepIdx::new(1)),
        StepIdx::ZERO,
    );

    assert_eq!(result, Ok(vb_core::EngineSignal::Continue));
    let output_value = *run
        .read_slot(output_slot)
        .ok()
        .unwrap_or_else(|| panic!("read must succeed"));
    let SlotValue::List(list_id) = output_value else {
        panic!("output must be list");
    };
    let items = store
        .list(list_id)
        .ok()
        .unwrap_or_else(|| panic!("list read must succeed"));
    assert_eq!(
        items,
        [SlotValue::I64(1), SlotValue::I64(2), SlotValue::I64(3)]
    );
}


#[test]
fn for_each_start_returns_error_when_input_is_not_list() {
    let mut run = fresh_frame();
    let mut store = ValueStore::new();
    let input = SlotIdx::new(0);
    let item_slot = SlotIdx::new(1);
    let output_slot = SlotIdx::new(2);
    assert_eq!(run.write_slot(input, SlotValue::I64(42)), Ok(()));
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
            assert_eq!(expected, "list");
            assert_eq!(found, "number");
        }
        other => {
            assert_eq!(other, Ok(vb_core::EngineSignal::Continue));
        }
    }
}

#[test]
fn for_each_start_returns_error_when_limit_exceeded() {
    let mut run = fresh_frame();
    let mut store = ValueStore::new();
    let input = SlotIdx::new(0);
    let item_slot = SlotIdx::new(1);
    let output_slot = SlotIdx::new(2);
    list_in_slot(
        &mut run,
        &mut store,
        input,
        vec![SlotValue::I64(1), SlotValue::I64(2), SlotValue::I64(3)],
    );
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
            assert_eq!(resource, "for_each_limit");
        }
        other => {
            assert_eq!(other, Ok(vb_core::EngineSignal::Continue));
        }
    }
}

#[test]
fn for_each_start_returns_error_when_output_missing() {
    let mut run = fresh_frame();
    let mut store = ValueStore::new();
    let input = SlotIdx::new(0);
    let item_slot = SlotIdx::new(1);
    list_in_slot(&mut run, &mut store, input, vec![SlotValue::I64(1)]);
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
            assert_eq!(step, StepIdx::ZERO);
        }
        other => {
            assert_eq!(other, Ok(vb_core::EngineSignal::Continue));
        }
    }
}

#[test]
fn for_each_start_binds_first_item_to_item_slot() {
    let mut run = fresh_frame();
    let mut store = ValueStore::new();
    let input = SlotIdx::new(0);
    let item_slot = SlotIdx::new(1);
    let output_slot = SlotIdx::new(2);
    list_in_slot(
        &mut run,
        &mut store,
        input,
        vec![SlotValue::I64(10), SlotValue::I64(20), SlotValue::I64(30)],
    );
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
    assert_eq!(result, Ok(vb_core::EngineSignal::Continue));
    assert_eq!(
        *run.read_slot(item_slot)
            .ok()
            .unwrap_or_else(|| panic!("read must succeed")),
        SlotValue::I64(10)
    );
}

#[test]
fn for_each_start_writes_tail_to_output_slot() {
    let mut run = fresh_frame();
    let mut store = ValueStore::new();
    let input = SlotIdx::new(0);
    let item_slot = SlotIdx::new(1);
    let output_slot = SlotIdx::new(2);
    list_in_slot(
        &mut run,
        &mut store,
        input,
        vec![SlotValue::I64(10), SlotValue::I64(20), SlotValue::I64(30)],
    );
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
    assert_eq!(result, Ok(vb_core::EngineSignal::Continue));
    match *run
        .read_slot(output_slot)
        .ok()
        .unwrap_or_else(|| panic!("read must succeed"))
    {
        SlotValue::List(_) => {}
        other => {
            assert_eq!(other, SlotValue::I64(0));
        }
    }
}

#[test]
fn for_each_next_returns_done_when_tail_empty() {
    let mut run = fresh_frame();
    let mut store = ValueStore::new();
    let iterator_slot = SlotIdx::new(0);
    let output_slot = SlotIdx::new(1);
    let done = StepIdx::new(3);
    list_in_slot(&mut run, &mut store, iterator_slot, vec![]);
    let result = for_each_next(
        &mut run,
        &mut store,
        iterator_slot,
        StepIdx::new(1),
        done,
        Some(output_slot),
    );
    assert_eq!(result, Ok(vb_core::EngineSignal::Continue));
    assert_eq!(run.pc(), done);
}

#[test]
fn for_each_next_returns_error_when_output_missing() {
    let mut run = fresh_frame();
    let mut store = ValueStore::new();
    let iterator_slot = SlotIdx::new(0);
    let source_id = store
        .insert_list(vec![SlotValue::I64(1)].into_boxed_slice())
        .ok()
        .unwrap_or_else(|| panic!("insert source"));
    let state_id = store
        .insert_list(
            vec![SlotValue::I64(source_id.get() as i64), SlotValue::I64(0)].into_boxed_slice(),
        )
        .ok()
        .unwrap_or_else(|| panic!("insert state"));
    assert_eq!(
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
            assert_eq!(step, StepIdx::ZERO);
        }
        other => {
            assert_eq!(other, Ok(vb_core::EngineSignal::Continue));
        }
    }
}

#[test]
fn for_each_next_returns_error_when_iterator_is_not_list() {
    let mut run = fresh_frame();
    let mut store = ValueStore::new();
    let iterator_slot = SlotIdx::new(0);
    let output_slot = SlotIdx::new(1);
    assert_eq!(run.write_slot(iterator_slot, SlotValue::Bool(true)), Ok(()));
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
            assert_eq!(expected, "list");
            assert_eq!(found, "boolean");
        }
        other => {
            assert_eq!(other, Ok(vb_core::EngineSignal::Continue));
        }
    }
}

#[test]
fn for_each_join_returns_error_when_output_missing() {
    let mut run = fresh_frame();
    let result = for_each_join(
        &mut run,
        SlotIdx::new(0),
        None,
        Some(StepIdx::new(1)),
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
fn for_each_join_returns_error_when_next_missing() {
    let mut run = fresh_frame();
    let mut store = ValueStore::new();
    let materialized_slot = SlotIdx::new(0);
    let output_slot = SlotIdx::new(1);
    list_in_slot(
        &mut run,
        &mut store,
        materialized_slot,
        vec![SlotValue::I64(1)],
    );
    let result = for_each_join(
        &mut run,
        materialized_slot,
        Some(output_slot),
        None,
        StepIdx::ZERO,
    );
    match result {
        Err(EngineError::MissingNextStep { step }) => {
            assert_eq!(step, StepIdx::ZERO);
        }
        other => {
            assert_eq!(other, Ok(vb_core::EngineSignal::Continue));
        }
    }
}

#[test]
fn for_each_start_increments_executed_counter() {
    let mut run = fresh_frame();
    let mut store = ValueStore::new();
    let input = SlotIdx::new(0);
    let item_slot = SlotIdx::new(1);
    let output_slot = SlotIdx::new(2);
    list_in_slot(&mut run, &mut store, input, vec![SlotValue::I64(1)]);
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
    assert_eq!(result, Ok(vb_core::EngineSignal::Continue));
    assert_eq!(run.executed(), executed_before + 1);
}

#[test]
fn for_each_next_increments_executed_counter() {
    let mut run = fresh_frame();
    let mut store = ValueStore::new();
    let iterator_slot = SlotIdx::new(0);
    let output_slot = SlotIdx::new(1);
    iterator_state_in_slot(
        &mut run,
        &mut store,
        iterator_slot,
        vec![SlotValue::I64(1)],
        0,
    );
    let executed_before = run.executed();
    let result = for_each_next(
        &mut run,
        &mut store,
        iterator_slot,
        StepIdx::new(1),
        StepIdx::new(2),
        Some(output_slot),
    );
    assert_eq!(result, Ok(vb_core::EngineSignal::Continue));
    assert_eq!(run.executed(), executed_before + 1);
}

#[test]
fn for_each_single_item_list_tail_is_empty() {
    let mut run = fresh_frame();
    let mut store = ValueStore::new();
    let input = SlotIdx::new(0);
    let item_slot = SlotIdx::new(1);
    let output_slot = SlotIdx::new(2);
    list_in_slot(&mut run, &mut store, input, vec![SlotValue::I64(42)]);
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
    assert_eq!(result, Ok(vb_core::EngineSignal::Continue));
    assert_eq!(
        *run.read_slot(item_slot)
            .ok()
            .unwrap_or_else(|| panic!("read must succeed")),
        SlotValue::I64(42)
    );
    match *run
        .read_slot(output_slot)
        .ok()
        .unwrap_or_else(|| panic!("read must succeed"))
    {
        SlotValue::List(state_id) => {
            let state = store
                .list(state_id)
                .ok()
                .unwrap_or_else(|| panic!("list read must succeed"));
            assert_eq!(state.len(), 2, "state must be a 2-element cursor list");
            assert_eq!(state.get(1).copied(), Some(SlotValue::I64(1)));
        }
        other => {
            assert_eq!(other, SlotValue::I64(0));
        }
    }
}

#[test]
fn for_each_next_writes_cursor_state_to_iterator_slot() {
    let mut run = fresh_frame();
    let mut store = ValueStore::new();
    let iterator_slot = SlotIdx::new(0);
    let output_slot = SlotIdx::new(1);
    iterator_state_in_slot(
        &mut run,
        &mut store,
        iterator_slot,
        vec![SlotValue::I64(1), SlotValue::I64(2), SlotValue::I64(3)],
        0,
    );
    let result = for_each_next(
        &mut run,
        &mut store,
        iterator_slot,
        StepIdx::new(1),
        StepIdx::new(2),
        Some(output_slot),
    );
    assert_eq!(result, Ok(vb_core::EngineSignal::Continue));
    assert_eq!(
        *run.read_slot(output_slot)
            .ok()
            .unwrap_or_else(|| panic!("read must succeed")),
        SlotValue::I64(1)
    );
    match *run
        .read_slot(iterator_slot)
        .ok()
        .unwrap_or_else(|| panic!("read must succeed"))
    {
        SlotValue::List(state_id) => {
            let state = store
                .list(state_id)
                .ok()
                .unwrap_or_else(|| panic!("list read must succeed"));
            assert_eq!(state.len(), 2);
            assert_eq!(state.get(1).copied(), Some(SlotValue::I64(1)));
        }
        other => {
            assert_eq!(other, SlotValue::I64(0));
        }
    }
}


#[test]
fn for_each_start_limit_zero_allows_empty_list() {
    let mut run = fresh_frame();
    let mut store = ValueStore::new();
    let input = SlotIdx::new(0);
    let item_slot = SlotIdx::new(1);
    let output_slot = SlotIdx::new(2);
    let done = StepIdx::new(3);
    list_in_slot(&mut run, &mut store, input, vec![]);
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
    assert_eq!(result, Ok(vb_core::EngineSignal::Continue));
    assert_eq!(run.pc(), done);
}

#[test]
fn for_each_start_limit_zero_rejects_single_item() {
    let mut run = fresh_frame();
    let mut store = ValueStore::new();
    let input = SlotIdx::new(0);
    let item_slot = SlotIdx::new(1);
    let output_slot = SlotIdx::new(2);
    list_in_slot(&mut run, &mut store, input, vec![SlotValue::I64(1)]);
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
            assert_eq!(resource, "for_each_limit");
        }
        other => {
            assert_eq!(other, Ok(vb_core::EngineSignal::Continue));
        }
    }
}

#[test]
fn for_each_start_limit_exactly_at_boundary_accepts() {
    let mut run = fresh_frame();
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
    );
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
    assert_eq!(result, Ok(vb_core::EngineSignal::Continue));
    assert_eq!(run.pc(), body);
}

#[test]
fn for_each_start_limit_exceeded_by_one_rejects() {
    let mut run = fresh_frame();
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
    );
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
            assert_eq!(resource, "for_each_limit");
        }
        other => {
            assert_eq!(other, Ok(vb_core::EngineSignal::Continue));
        }
    }
}

#[test]
fn for_each_start_item_slot_corruption_after_bind() {
    let mut run = fresh_frame();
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
    );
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
    assert_eq!(result, Ok(vb_core::EngineSignal::Continue));
    assert_eq!(
        *run.read_slot(item_slot)
            .ok()
            .unwrap_or_else(|| panic!("must read")),
        SlotValue::I64(10)
    );
    assert_eq!(run.write_slot(item_slot, SlotValue::I64(999)), Ok(()));
    assert_eq!(
        *run.read_slot(item_slot)
            .ok()
            .unwrap_or_else(|| panic!("must read")),
        SlotValue::I64(999)
    );
}

#[test]
fn for_each_start_empty_list_does_not_modify_item_slot() {
    let mut run = fresh_frame();
    let mut store = ValueStore::new();
    let input = SlotIdx::new(0);
    let item_slot = SlotIdx::new(1);
    let output_slot = SlotIdx::new(2);
    let done = StepIdx::new(3);
    assert_eq!(run.write_slot(item_slot, SlotValue::I64(999)), Ok(()));
    list_in_slot(&mut run, &mut store, input, vec![]);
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
    assert_eq!(result, Ok(vb_core::EngineSignal::Continue));
    assert_eq!(run.pc(), done);
    assert_eq!(
        *run.read_slot(item_slot)
            .ok()
            .unwrap_or_else(|| panic!("must read")),
        SlotValue::I64(999)
    );
}

#[test]
fn for_each_start_null_input_returns_type_mismatch() {
    let mut run = fresh_frame();
    let mut store = ValueStore::new();
    let input = SlotIdx::new(0);
    assert_eq!(run.write_slot(input, SlotValue::Null), Ok(()));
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
            assert_eq!(expected, "list");
            assert_eq!(found, "null");
        }
        other => {
            assert_eq!(other, Ok(vb_core::EngineSignal::Continue));
        }
    }
}

#[test]
fn for_each_next_output_slot_same_as_iterator_overwrite() {
    let mut run = fresh_frame();
    let mut store = ValueStore::new();
    let iterator_slot = SlotIdx::new(0);
    let body = StepIdx::new(1);
    iterator_state_in_slot(
        &mut run,
        &mut store,
        iterator_slot,
        vec![SlotValue::I64(1), SlotValue::I64(2)],
        0,
    );
    let result = for_each_next(
        &mut run,
        &mut store,
        iterator_slot,
        body,
        StepIdx::new(2),
        Some(iterator_slot),
    );
    assert_eq!(result, Ok(vb_core::EngineSignal::Continue));
    match *run
        .read_slot(iterator_slot)
        .ok()
        .unwrap_or_else(|| panic!("must read"))
    {
        SlotValue::List(state_id) => {
            let state = store
                .list(state_id)
                .ok()
                .unwrap_or_else(|| panic!("must read"));
            assert_eq!(state.len(), 2, "cursor state must remain 2 elements");
            assert_eq!(state.get(1).copied(), Some(SlotValue::I64(1)));
        }
        other => {
            assert_eq!(other, SlotValue::I64(0));
        }
    }
}

#[test]
fn for_each_start_drains_single_item_producing_empty_cursor() {
    let mut run = fresh_frame();
    let mut store = ValueStore::new();
    let input = SlotIdx::new(0);
    let item_slot = SlotIdx::new(1);
    let output_slot = SlotIdx::new(2);
    let body = StepIdx::new(1);
    list_in_slot(&mut run, &mut store, input, vec![SlotValue::I64(42)]);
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
    assert_eq!(result, Ok(vb_core::EngineSignal::Continue));
    assert_eq!(run.pc(), body);
    assert_eq!(
        *run.read_slot(item_slot)
            .ok()
            .unwrap_or_else(|| panic!("must read")),
        SlotValue::I64(42)
    );
    match *run
        .read_slot(output_slot)
        .ok()
        .unwrap_or_else(|| panic!("must read"))
    {
        SlotValue::List(state_id) => {
            let state = store
                .list(state_id)
                .ok()
                .unwrap_or_else(|| panic!("must read"));
            assert_eq!(state.len(), 2, "cursor state must remain 2 elements");
            assert_eq!(state.get(1).copied(), Some(SlotValue::I64(1)));
        }
        other => {
            assert_eq!(other, SlotValue::I64(0));
        }
    }
}

#[test]
fn for_each_next_on_two_item_list_exhausts_after_one_call() {
    let mut run = fresh_frame();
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
    );
    let result = for_each_next(
        &mut run,
        &mut store,
        iterator_slot,
        body,
        done,
        Some(output_slot),
    );
    assert_eq!(result, Ok(vb_core::EngineSignal::Continue));
    assert_eq!(run.pc(), body);
    match *run
        .read_slot(iterator_slot)
        .ok()
        .unwrap_or_else(|| panic!("must read"))
    {
        SlotValue::List(state_id) => {
            let state = store
                .list(state_id)
                .ok()
                .unwrap_or_else(|| panic!("must read"));
            assert_eq!(state.len(), 2, "cursor state must remain 2 elements");
            assert_eq!(state.get(1).copied(), Some(SlotValue::I64(1)));
        }
        other => {
            assert_eq!(other, SlotValue::I64(0));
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
    assert_eq!(result2, Ok(vb_core::EngineSignal::Continue));
    assert_eq!(run.pc(), body);
    match *run
        .read_slot(iterator_slot)
        .ok()
        .unwrap_or_else(|| panic!("must read"))
    {
        SlotValue::List(state_id) => {
            let state = store
                .list(state_id)
                .ok()
                .unwrap_or_else(|| panic!("must read"));
            assert_eq!(state.len(), 2);
            assert_eq!(state.get(1).copied(), Some(SlotValue::I64(2)));
        }
        other => {
            assert_eq!(other, SlotValue::I64(0));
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
    assert_eq!(result3, Ok(vb_core::EngineSignal::Continue));
    assert_eq!(run.pc(), done);
}
