#[test]
fn rp016_iterator_state_is_bounded_cursor_not_tail() {
    const N: usize = 64;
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
        (0..N).map(|i| SlotValue::I64(i as i64)).collect(),
    );

    let result = for_each_start(
        &mut run,
        &mut store,
        input,
        item_slot,
        1024,
        body,
        done,
        Some(iter_slot),
    );
    assert_eq!(result, Ok(vb_core::EngineSignal::Continue));

    let state_id = match *run
        .read_slot(iter_slot)
        .ok()
        .unwrap_or_else(|| panic!("read must succeed"))
    {
        SlotValue::List(id) => id,
        other => panic!("expected list in iter_slot, got {other:?}"),
    };
    let state_items = store
        .list(state_id)
        .ok()
        .unwrap_or_else(|| panic!("list read must succeed"));
    assert_eq!(
        state_items.len(),
        2,
        "RP-016 fix: iterator state must be a 2-element (source_id, cursor) list, got len {} for source size {N}",
        state_items.len()
    );

    for _ in 1..N {
        let _ = run.set_pc(body);
        let _ = run.mark_succeeded(body);
        let next = for_each_next(&mut run, &mut store, iter_slot, body, done, Some(item_slot));
        assert_eq!(next, Ok(vb_core::EngineSignal::Continue));
        let state_id = match *run
            .read_slot(iter_slot)
            .ok()
            .unwrap_or_else(|| panic!("read must succeed"))
        {
            SlotValue::List(id) => id,
            other => panic!("expected list in iter_slot, got {other:?}"),
        };
        let state_items = store
            .list(state_id)
            .ok()
            .unwrap_or_else(|| panic!("list read must succeed"));
        assert_eq!(
            state_items.len(),
            2,
            "RP-016 fix: iterator state must remain 2 elements at every step"
        );
    }

    let _ = run.set_pc(body);
    let _ = run.mark_succeeded(body);
    let final_step = for_each_next(&mut run, &mut store, iter_slot, body, done, Some(item_slot));
    assert_eq!(final_step, Ok(vb_core::EngineSignal::Continue));
    assert_eq!(run.pc(), done);
}
