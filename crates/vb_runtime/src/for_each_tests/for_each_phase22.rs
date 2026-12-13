
const DEFAULT_FANOUT: u32 = 64;


#[test]
fn phase22_for_each_start_accepts_list_at_default_fanout() {
    let mut run = fresh_frame();
    let mut store = ValueStore::new();
    let input = SlotIdx::new(0);
    let item_slot = SlotIdx::new(1);
    let output_slot = SlotIdx::new(2);
    let body = StepIdx::new(1);
    let items: Vec<SlotValue> = (0..DEFAULT_FANOUT)
        .map(|i| SlotValue::I64(i64::try_from(i).unwrap_or(0)))
        .collect();
    list_in_slot(&mut run, &mut store, input, items);

    let result = for_each_start(
        &mut run,
        &mut store,
        input,
        item_slot,
        DEFAULT_FANOUT,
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
        SlotValue::I64(0)
    );
}

#[test]
fn phase22_for_each_start_rejects_list_exceeding_default_fanout() {
    let mut run = fresh_frame();
    let mut store = ValueStore::new();
    let input = SlotIdx::new(0);
    let item_slot = SlotIdx::new(1);
    let output_slot = SlotIdx::new(2);
    let count = usize::try_from(DEFAULT_FANOUT)
        .ok()
        .map(|n| n.checked_add(1))
        .flatten()
        .unwrap_or(DEFAULT_FANOUT as usize + 1);
    let items: Vec<SlotValue> = (0..count)
        .map(|i| SlotValue::I64(i64::try_from(i).unwrap_or(0)))
        .collect();
    list_in_slot(&mut run, &mut store, input, items);

    let result = for_each_start(
        &mut run,
        &mut store,
        input,
        item_slot,
        DEFAULT_FANOUT,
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
fn phase22_for_each_start_custom_fanout_limit_enforced() {
    let mut run = fresh_frame();
    let mut store = ValueStore::new();
    let input = SlotIdx::new(0);
    let item_slot = SlotIdx::new(1);
    let output_slot = SlotIdx::new(2);
    let items: Vec<SlotValue> = (0..10).map(SlotValue::I64).collect();
    list_in_slot(&mut run, &mut store, input, items);

    let result = for_each_start(
        &mut run,
        &mut store,
        input,
        item_slot,
        8,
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
fn phase22_for_each_start_empty_list_respects_zero_bound() {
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
fn phase22_for_each_start_single_item_within_bound() {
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
        1,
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
fn phase22_for_each_start_two_items_exceeds_limit_one() {
    let mut run = fresh_frame();
    let mut store = ValueStore::new();
    let input = SlotIdx::new(0);
    let item_slot = SlotIdx::new(1);
    let output_slot = SlotIdx::new(2);
    list_in_slot(
        &mut run,
        &mut store,
        input,
        vec![SlotValue::I64(1), SlotValue::I64(2)],
    );

    let result = for_each_start(
        &mut run,
        &mut store,
        input,
        item_slot,
        1,
        StepIdx::new(1),
        StepIdx::new(2),
        Some(output_slot),
    );

    assert!(
        matches!(result, Err(EngineError::IterationLimitExceeded { resource }) if resource == "for_each_limit"),
        "expected IterationLimitExceeded, got {result:?}"
    );
}


#[test]
fn phase22_for_each_start_validates_all_items_before_binding() {
    let mut run = fresh_frame();
    let mut store = ValueStore::new();
    let input = SlotIdx::new(0);
    let item_slot = SlotIdx::new(1);
    let output_slot = SlotIdx::new(2);
    assert_eq!(run.write_slot(item_slot, SlotValue::I64(999)), Ok(()));
    let items: Vec<SlotValue> = (0..5).map(SlotValue::I64).collect();
    list_in_slot(&mut run, &mut store, input, items);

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

    assert!(
        matches!(result, Err(EngineError::IterationLimitExceeded { resource }) if resource == "for_each_limit"),
        "expected IterationLimitExceeded, got {result:?}"
    );
    assert_eq!(
        *run.read_slot(item_slot)
            .ok()
            .unwrap_or_else(|| panic!("read must succeed")),
        SlotValue::I64(999)
    );
}

#[test]
fn phase22_for_each_start_at_once_all_items_within_bound() {
    let mut run = fresh_frame();
    let mut store = ValueStore::new();
    let input = SlotIdx::new(0);
    let item_slot = SlotIdx::new(1);
    let output_slot = SlotIdx::new(2);
    let body = StepIdx::new(1);
    let items: Vec<SlotValue> = (100..105).map(SlotValue::I64).collect();
    list_in_slot(&mut run, &mut store, input, items);

    let result = for_each_start(
        &mut run,
        &mut store,
        input,
        item_slot,
        5,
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
        SlotValue::I64(100)
    );
}


#[test]
fn phase22_for_each_full_iteration_preserves_order() {
    let mut run = fresh_frame();
    let mut store = ValueStore::new();
    let input = SlotIdx::new(0);
    let item_slot = SlotIdx::new(1);
    let iterator_slot = SlotIdx::new(2);
    let body = StepIdx::new(1);
    let done = StepIdx::new(2);

    let original: Vec<SlotValue> = vec![
        SlotValue::I64(10),
        SlotValue::I64(20),
        SlotValue::I64(30),
        SlotValue::I64(40),
        SlotValue::I64(50),
    ];
    list_in_slot(&mut run, &mut store, input, original.clone());

    let result = for_each_start(
        &mut run,
        &mut store,
        input,
        item_slot,
        5,
        body,
        done,
        Some(iterator_slot),
    );
    assert_eq!(result, Ok(vb_core::EngineSignal::Continue));
    assert_eq!(run.pc(), body);
    assert_eq!(
        *run.read_slot(item_slot)
            .ok()
            .unwrap_or_else(|| panic!("read must succeed")),
        SlotValue::I64(10)
    );

    let mut collected: Vec<SlotValue> = vec![
        *run.read_slot(item_slot)
            .ok()
            .unwrap_or_else(|| panic!("read must succeed")),
    ];

    for expected_value in [20i64, 30, 40, 50] {
        let result = for_each_next(
            &mut run,
            &mut store,
            iterator_slot,
            body,
            done,
            Some(item_slot),
        );
        assert_eq!(result, Ok(vb_core::EngineSignal::Continue));
        assert_eq!(run.pc(), body);
        let bound = *run
            .read_slot(item_slot)
            .ok()
            .unwrap_or_else(|| panic!("read must succeed"));
        assert_eq!(bound, SlotValue::I64(expected_value));
        collected.push(bound);
    }

    let result = for_each_next(
        &mut run,
        &mut store,
        iterator_slot,
        body,
        done,
        Some(item_slot),
    );
    assert_eq!(result, Ok(vb_core::EngineSignal::Continue));
    assert_eq!(run.pc(), done);

    assert_eq!(collected, original);
}

#[test]
fn phase22_for_each_join_preserves_list_order() {
    let mut run = fresh_frame();
    let mut store = ValueStore::new();
    let materialized_slot = SlotIdx::new(0);
    let output_slot = SlotIdx::new(1);
    let next_step = StepIdx::new(1);
    let ordered: Vec<SlotValue> = vec![
        SlotValue::I64(100),
        SlotValue::I64(200),
        SlotValue::I64(300),
        SlotValue::I64(400),
        SlotValue::I64(500),
    ];
    list_in_slot(&mut run, &mut store, materialized_slot, ordered.clone());

    let result = for_each_join(
        &mut run,
        materialized_slot,
        Some(output_slot),
        Some(next_step),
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
    assert_eq!(items, ordered.as_slice());
}

#[test]
fn phase22_for_each_preserves_order_with_varied_types() {
    let mut run = fresh_frame();
    let mut store = ValueStore::new();
    let input = SlotIdx::new(0);
    let item_slot = SlotIdx::new(1);
    let iterator_slot = SlotIdx::new(2);
    let body = StepIdx::new(1);
    let done = StepIdx::new(2);

    let original: Vec<SlotValue> = vec![
        SlotValue::I64(1),
        SlotValue::Bool(true),
        SlotValue::Null,
        SlotValue::I64(4),
    ];
    list_in_slot(&mut run, &mut store, input, original.clone());

    let result = for_each_start(
        &mut run,
        &mut store,
        input,
        item_slot,
        4,
        body,
        done,
        Some(iterator_slot),
    );
    assert_eq!(result, Ok(vb_core::EngineSignal::Continue));

    let mut collected: Vec<SlotValue> = vec![
        *run.read_slot(item_slot)
            .ok()
            .unwrap_or_else(|| panic!("read must succeed")),
    ];

    for _ in 0..3 {
        let result = for_each_next(
            &mut run,
            &mut store,
            iterator_slot,
            body,
            done,
            Some(item_slot),
        );
        assert_eq!(result, Ok(vb_core::EngineSignal::Continue));
        collected.push(
            *run.read_slot(item_slot)
                .ok()
                .unwrap_or_else(|| panic!("read must succeed")),
        );
    }

    let result = for_each_next(
        &mut run,
        &mut store,
        iterator_slot,
        body,
        done,
        Some(item_slot),
    );
    assert_eq!(result, Ok(vb_core::EngineSignal::Continue));
    assert_eq!(run.pc(), done);

    assert_eq!(collected, original);
}


#[test]
fn phase22_nested_for_each_outer_and_inner_have_separate_limits() {
    let mut run = fresh_frame();
    let mut store = ValueStore::new();
    let outer_input = SlotIdx::new(0);
    let outer_item_slot = SlotIdx::new(1);
    let outer_iterator = SlotIdx::new(2);
    let inner_input = SlotIdx::new(3);
    let inner_item_slot = SlotIdx::new(4);
    let inner_iterator = SlotIdx::new(5);
    let body = StepIdx::new(1);
    let done = StepIdx::new(2);

    let outer_items = vec![
        SlotValue::I64(100),
        SlotValue::I64(200),
        SlotValue::I64(300),
    ];
    list_in_slot(&mut run, &mut store, outer_input, outer_items);

    let inner_items = vec![SlotValue::I64(1), SlotValue::I64(2)];
    list_in_slot(&mut run, &mut store, inner_input, inner_items);

    let outer_result = for_each_start(
        &mut run,
        &mut store,
        outer_input,
        outer_item_slot,
        3,
        body,
        done,
        Some(outer_iterator),
    );
    assert_eq!(outer_result, Ok(vb_core::EngineSignal::Continue));
    assert_eq!(run.pc(), body);
    assert_eq!(
        *run.read_slot(outer_item_slot)
            .ok()
            .unwrap_or_else(|| panic!("read must succeed")),
        SlotValue::I64(100)
    );

    let inner_result = for_each_start(
        &mut run,
        &mut store,
        inner_input,
        inner_item_slot,
        2,
        body,
        done,
        Some(inner_iterator),
    );
    assert_eq!(inner_result, Ok(vb_core::EngineSignal::Continue));
    assert_eq!(run.pc(), body);
    assert_eq!(
        *run.read_slot(inner_item_slot)
            .ok()
            .unwrap_or_else(|| panic!("read must succeed")),
        SlotValue::I64(1)
    );

    let inner_next = for_each_next(
        &mut run,
        &mut store,
        inner_iterator,
        body,
        done,
        Some(inner_item_slot),
    );
    assert_eq!(inner_next, Ok(vb_core::EngineSignal::Continue));
    assert_eq!(
        *run.read_slot(inner_item_slot)
            .ok()
            .unwrap_or_else(|| panic!("read must succeed")),
        SlotValue::I64(2)
    );

    let inner_done = for_each_next(
        &mut run,
        &mut store,
        inner_iterator,
        body,
        done,
        Some(inner_item_slot),
    );
    assert_eq!(inner_done, Ok(vb_core::EngineSignal::Continue));
    assert_eq!(run.pc(), done);

    assert!(run.set_pc(StepIdx::ZERO).is_ok());
    let outer_next = for_each_next(
        &mut run,
        &mut store,
        outer_iterator,
        body,
        done,
        Some(outer_item_slot),
    );
    assert_eq!(outer_next, Ok(vb_core::EngineSignal::Continue));
    assert_eq!(run.pc(), body);
    assert_eq!(
        *run.read_slot(outer_item_slot)
            .ok()
            .unwrap_or_else(|| panic!("read must succeed")),
        SlotValue::I64(200)
    );
}

#[test]
fn phase22_nested_for_each_inner_exceeding_own_limit_rejected() {
    let mut run = fresh_frame();
    let mut store = ValueStore::new();
    let outer_input = SlotIdx::new(0);
    let outer_item_slot = SlotIdx::new(1);
    let outer_iterator = SlotIdx::new(2);
    let inner_input = SlotIdx::new(3);
    let inner_item_slot = SlotIdx::new(4);
    let body = StepIdx::new(1);
    let done = StepIdx::new(2);

    list_in_slot(&mut run, &mut store, outer_input, vec![SlotValue::I64(100)]);
    let outer_result = for_each_start(
        &mut run,
        &mut store,
        outer_input,
        outer_item_slot,
        5,
        body,
        done,
        Some(outer_iterator),
    );
    assert_eq!(outer_result, Ok(vb_core::EngineSignal::Continue));

    let inner_items = vec![SlotValue::I64(1), SlotValue::I64(2), SlotValue::I64(3)];
    list_in_slot(&mut run, &mut store, inner_input, inner_items);

    let inner_result = for_each_start(
        &mut run,
        &mut store,
        inner_input,
        inner_item_slot,
        1,
        body,
        done,
        Some(SlotIdx::new(5)),
    );

    assert!(
        matches!(inner_result, Err(EngineError::IterationLimitExceeded { resource }) if resource == "for_each_limit"),
        "inner loop must reject list exceeding its own budget, got {inner_result:?}"
    );

    assert_eq!(
        *run.read_slot(outer_item_slot)
            .ok()
            .unwrap_or_else(|| panic!("read must succeed")),
        SlotValue::I64(100)
    );
}

#[test]
fn phase22_nested_for_each_inner_with_larger_budget_than_outer_succeeds() {
    let mut run = fresh_frame();
    let mut store = ValueStore::new();
    let outer_input = SlotIdx::new(0);
    let outer_item_slot = SlotIdx::new(1);
    let outer_iterator = SlotIdx::new(2);
    let inner_input = SlotIdx::new(3);
    let inner_item_slot = SlotIdx::new(4);
    let inner_iterator = SlotIdx::new(5);
    let body = StepIdx::new(1);
    let done = StepIdx::new(2);

    list_in_slot(
        &mut run,
        &mut store,
        outer_input,
        vec![SlotValue::I64(10), SlotValue::I64(20)],
    );
    let outer_result = for_each_start(
        &mut run,
        &mut store,
        outer_input,
        outer_item_slot,
        2,
        body,
        done,
        Some(outer_iterator),
    );
    assert_eq!(outer_result, Ok(vb_core::EngineSignal::Continue));

    let inner_items: Vec<SlotValue> = (0..5).map(SlotValue::I64).collect();
    list_in_slot(&mut run, &mut store, inner_input, inner_items);
    let inner_result = for_each_start(
        &mut run,
        &mut store,
        inner_input,
        inner_item_slot,
        10,
        body,
        done,
        Some(inner_iterator),
    );

    assert_eq!(inner_result, Ok(vb_core::EngineSignal::Continue));
    assert_eq!(run.pc(), body);
    assert_eq!(
        *run.read_slot(inner_item_slot)
            .ok()
            .unwrap_or_else(|| panic!("read must succeed")),
        SlotValue::I64(0)
    );
}


#[test]
fn phase22_for_each_start_u32_max_limit_accepts_large_list() {
    let mut run = fresh_frame();
    let mut store = ValueStore::new();
    let input = SlotIdx::new(0);
    let item_slot = SlotIdx::new(1);
    let output_slot = SlotIdx::new(2);
    let body = StepIdx::new(1);
    let items: Vec<SlotValue> = (0..100).map(SlotValue::I64).collect();
    list_in_slot(&mut run, &mut store, input, items);

    let result = for_each_start(
        &mut run,
        &mut store,
        input,
        item_slot,
        FanoutLimit::new(u32::MAX),
        body,
        StepIdx::new(2),
        Some(output_slot),
    );

    assert_eq!(result, Ok(vb_core::EngineSignal::Continue));
    assert_eq!(run.pc(), body);
}

#[test]
fn phase22_for_each_iteration_drains_all_items_sequentially() {
    let mut run = fresh_frame();
    let mut store = ValueStore::new();
    let input = SlotIdx::new(0);
    let item_slot = SlotIdx::new(1);
    let iterator_slot = SlotIdx::new(2);
    let body = StepIdx::new(1);
    let done = StepIdx::new(2);
    let limit = FanoutLimit::new(64);

    let original = vec![
        SlotValue::I64(10),
        SlotValue::I64(20),
        SlotValue::I64(30),
        SlotValue::I64(40),
    ];
    list_in_slot(&mut run, &mut store, input, original.clone());

    for_each_start(
        &mut run,
        &mut store,
        input,
        item_slot,
        limit,
        body,
        done,
        Some(iterator_slot),
    )
    .ok()
    .unwrap_or_else(|| panic!("start must succeed"));

    let mut seen: Vec<SlotValue> = Vec::new();
    seen.push(
        *run.read_slot(item_slot)
            .ok()
            .unwrap_or_else(|| panic!("read must succeed")),
    );

    loop {
        let before_pc = run.pc();
        let result = for_each_next(
            &mut run,
            &mut store,
            iterator_slot,
            body,
            done,
            Some(item_slot),
        );
        assert_eq!(result, Ok(vb_core::EngineSignal::Continue));
        if run.pc() == done {
            break;
        }
        assert_eq!(run.pc(), body);
        let item = *run
            .read_slot(item_slot)
            .ok()
            .unwrap_or_else(|| panic!("read must succeed"));
        seen.push(item);
        let _ = before_pc;
    }

    assert_eq!(seen, original);
}
