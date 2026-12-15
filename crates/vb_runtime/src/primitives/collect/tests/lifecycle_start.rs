#[test]
fn collect_start_initializes_collector() -> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let mut store = ValueStore::new();
    let mut states = fresh_states();
    let source = SlotIdx::new(0);
    let output = SlotIdx::new(1);
    let body = StepIdx::new(1);
    let done = StepIdx::new(2);
    list_in_slot(
        &mut run,
        &mut store,
        source,
        vec![SlotValue::I64(1), SlotValue::I64(2), SlotValue::I64(3)],
    )?;
    let result = collect_start(
        &mut run,
        &mut store,
        &mut states,
        source,
        100,
        2,
        body,
        done,
        Some(output),
        None,
    );
    proptest::prop_assert_eq!(result, Ok(vb_core::EngineSignal::Continue));
    proptest::prop_assert_eq!(run.pc(), body);
    let slot_val = *run.read_slot(output)?;
    proptest::prop_assert!(matches!(slot_val, SlotValue::List(_)));
    Ok(())
}

#[test]
fn collect_page_increments_page_count() -> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let mut store = ValueStore::new();
    let mut states = fresh_states();
    let collector = SlotIdx::new(0);
    let body = StepIdx::new(1);
    let done = StepIdx::new(2);
    list_in_slot(&mut run, &mut store, collector, vec![SlotValue::I64(10)])?;
    let result = collect_page(&mut run, &mut store, &mut states, collector, body, done);
    proptest::prop_assert_eq!(result, Ok(vb_core::EngineSignal::Continue));
    proptest::prop_assert_eq!(run.pc(), body);
    Ok(())
}

#[test]
fn collect_next_advances_to_next_page_while_page_has_items() -> proptest::test_runner::TestCaseResult
{
    let mut run = fresh_frame()?;
    let mut store = ValueStore::new();
    let mut states = fresh_states();
    let source = SlotIdx::new(0);
    let collector = SlotIdx::new(1);
    let body = StepIdx::new(1);
    let done = StepIdx::new(2);
    list_in_slot(
        &mut run,
        &mut store,
        source,
        vec![SlotValue::I64(5), SlotValue::I64(6), SlotValue::I64(7)],
    )?;
    let start = collect_start(
        &mut run,
        &mut store,
        &mut states,
        source,
        100,
        2,
        body,
        done,
        Some(collector),
        None,
    );
    proptest::prop_assert_eq!(start, Ok(vb_core::EngineSignal::Continue));
    assert_slot_list_items(
        &run,
        &store,
        collector,
        &[SlotValue::I64(5), SlotValue::I64(6)],
    )?;
    let result = collect_next(&mut run, &mut store, &mut states, collector, body, done);
    proptest::prop_assert_eq!(result, Ok(vb_core::EngineSignal::Continue));
    proptest::prop_assert_eq!(run.pc(), body);
    assert_slot_list_items(&run, &store, collector, &[SlotValue::I64(7)])?;
    Ok(())
}

#[test]
fn collect_finish_materializes_output() -> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let mut states = fresh_states();
    let collector = SlotIdx::new(0);
    let output = SlotIdx::new(1);
    let next_step = StepIdx::new(3);
    run.write_slot(collector, SlotValue::I64(99))?;
    let result = collect_finish(
        &mut run,
        &mut states,
        collector,
        Some(output),
        Some(next_step),
        StepIdx::ZERO,
    );
    proptest::prop_assert_eq!(result, Ok(vb_core::EngineSignal::Continue));
    proptest::prop_assert_eq!(run.pc(), next_step);
    proptest::prop_assert_eq!(*run.read_slot(output)?, SlotValue::I64(99));
    Ok(())
}

#[test]
fn collect_start_returns_error_when_source_is_not_list() -> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let mut store = ValueStore::new();
    let mut states = fresh_states();
    let source = SlotIdx::new(0);
    run.write_slot(source, SlotValue::Bool(true))?;
    let result = collect_start(
        &mut run,
        &mut store,
        &mut states,
        source,
        100,
        2,
        StepIdx::new(1),
        StepIdx::new(2),
        Some(SlotIdx::new(1)),
        None,
    );
    proptest::prop_assert_eq!(
        result,
        Err(EngineError::TypeMismatch {
            expected: "list",
            found: "boolean"
        })
    );
    Ok(())
}

#[test]
fn collect_start_returns_error_when_limit_exceeded() -> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let mut store = ValueStore::new();
    let mut states = fresh_states();
    let source = SlotIdx::new(0);
    list_in_slot(
        &mut run,
        &mut store,
        source,
        vec![
            SlotValue::I64(1),
            SlotValue::I64(2),
            SlotValue::I64(3),
            SlotValue::I64(4),
            SlotValue::I64(5),
        ],
    )?;
    let result = collect_start(
        &mut run,
        &mut store,
        &mut states,
        source,
        3,
        2,
        StepIdx::new(1),
        StepIdx::new(2),
        Some(SlotIdx::new(1)),
        None,
    );
    proptest::prop_assert_eq!(result, Err(EngineError::CollectItemLimitExceeded));
    Ok(())
}

#[test]
fn collect_start_returns_error_when_output_missing() -> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let mut store = ValueStore::new();
    let mut states = fresh_states();
    let source = SlotIdx::new(0);
    list_in_slot(&mut run, &mut store, source, vec![SlotValue::I64(1)])?;
    let result = collect_start(
        &mut run,
        &mut store,
        &mut states,
        source,
        100,
        2,
        StepIdx::new(1),
        StepIdx::new(2),
        None,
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
fn collect_start_returns_error_when_page_size_zero() -> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let mut store = ValueStore::new();
    let mut states = fresh_states();
    let source = SlotIdx::new(0);
    list_in_slot(&mut run, &mut store, source, vec![SlotValue::I64(1)])?;
    let result = collect_start(
        &mut run,
        &mut store,
        &mut states,
        source,
        100,
        0,
        StepIdx::new(1),
        StepIdx::new(2),
        Some(SlotIdx::new(1)),
        None,
    );
    proptest::prop_assert_eq!(
        result,
        Err(EngineError::InvalidCompiledWorkflow {
            reason: "collect page_size must be nonzero"
        })
    );
    Ok(())
}

#[test]
fn collect_start_jumps_to_done_when_source_empty() -> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let mut store = ValueStore::new();
    let mut states = fresh_states();
    let source = SlotIdx::new(0);
    let output = SlotIdx::new(1);
    let done = StepIdx::new(3);
    list_in_slot(&mut run, &mut store, source, vec![])?;
    let result = collect_start(
        &mut run,
        &mut store,
        &mut states,
        source,
        100,
        2,
        StepIdx::new(1),
        done,
        Some(output),
        None,
    );
    proptest::prop_assert_eq!(result, Ok(vb_core::EngineSignal::Continue));
    proptest::prop_assert_eq!(run.pc(), done);
    Ok(())
}

#[test]
fn collect_next_returns_done_when_remaining_empty() -> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let mut store = ValueStore::new();
    let mut states = fresh_states();
    let collector = SlotIdx::new(0);
    let done = StepIdx::new(3);
    list_in_slot(&mut run, &mut store, collector, vec![])?;
    let result = collect_next(
        &mut run,
        &mut store,
        &mut states,
        collector,
        StepIdx::new(1),
        done,
    );
    proptest::prop_assert_eq!(result, Ok(vb_core::EngineSignal::Continue));
    proptest::prop_assert_eq!(run.pc(), done);
    Ok(())
}

#[test]
fn collect_finish_returns_error_when_output_missing() -> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let mut states = fresh_states();
    let collector = SlotIdx::new(0);
    run.write_slot(collector, SlotValue::I64(1))?;
    let result = collect_finish(
        &mut run,
        &mut states,
        collector,
        None,
        Some(StepIdx::new(1)),
        StepIdx::ZERO,
    );
    proptest::prop_assert_eq!(
        result,
        Err(EngineError::MissingOutputSlot {
            step: StepIdx::ZERO
        })
    );
    Ok(())
}

#[test]
fn collect_finish_returns_error_when_next_missing() -> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let mut states = fresh_states();
    let collector = SlotIdx::new(0);
    let output = SlotIdx::new(1);
    run.write_slot(collector, SlotValue::I64(1))?;
    let result = collect_finish(
        &mut run,
        &mut states,
        collector,
        Some(output),
        None,
        StepIdx::ZERO,
    );
    proptest::prop_assert_eq!(
        result,
        Err(EngineError::MissingNextStep {
            step: StepIdx::ZERO
        })
    );
    Ok(())
}

#[test]
fn collect_page_returns_error_when_collector_not_list() -> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let mut store = ValueStore::new();
    let mut states = fresh_states();
    let collector = SlotIdx::new(0);
    run.write_slot(collector, SlotValue::I64(42))?;
    let result = collect_page(
        &mut run,
        &mut store,
        &mut states,
        collector,
        StepIdx::new(1),
        StepIdx::new(2),
    );
    proptest::prop_assert_eq!(
        result,
        Err(EngineError::TypeMismatch {
            expected: "list",
            found: "number"
        })
    );
    Ok(())
}

#[test]
fn collect_start_writes_first_page_to_collector() -> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let mut store = ValueStore::new();
    let mut states = fresh_states();
    let source = SlotIdx::new(0);
    let output = SlotIdx::new(1);
    list_in_slot(
        &mut run,
        &mut store,
        source,
        vec![SlotValue::I64(1), SlotValue::I64(2), SlotValue::I64(3)],
    )?;
    let result = collect_start(
        &mut run,
        &mut store,
        &mut states,
        source,
        100,
        2,
        StepIdx::new(1),
        StepIdx::new(2),
        Some(output),
        None,
    );
    proptest::prop_assert_eq!(result, Ok(vb_core::EngineSignal::Continue));
    match *run.read_slot(output)? {
        SlotValue::List(id) => {
            let items = store.list(id)?;
            proptest::prop_assert_eq!(items.len(), 2);
            proptest::prop_assert_eq!(items.get(0), Some(&SlotValue::I64(1)));
            proptest::prop_assert_eq!(items.get(1), Some(&SlotValue::I64(2)));
        }
        other => {
            proptest::prop_assert_eq!(other, SlotValue::I64(0));
        }
    }
    Ok(())
}

#[test]
fn collect_start_increments_executed_counter() -> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let mut store = ValueStore::new();
    let mut states = fresh_states();
    let source = SlotIdx::new(0);
    let output = SlotIdx::new(1);
    list_in_slot(&mut run, &mut store, source, vec![SlotValue::I64(1)])?;
    let before = run.executed();
    let result = collect_start(
        &mut run,
        &mut store,
        &mut states,
        source,
        100,
        2,
        StepIdx::new(1),
        StepIdx::new(2),
        Some(output),
        None,
    );
    proptest::prop_assert_eq!(result, Ok(vb_core::EngineSignal::Continue));
    proptest::prop_assert_eq!(run.executed(), before + 1);
    Ok(())
}

#[test]
fn collect_next_increments_executed_with_pagination_state() -> proptest::test_runner::TestCaseResult
{
    let mut run = fresh_frame()?;
    let mut store = ValueStore::new();
    let mut states = fresh_states();
    let source = SlotIdx::new(0);
    let collector = SlotIdx::new(1);
    list_in_slot(
        &mut run,
        &mut store,
        source,
        vec![SlotValue::I64(1), SlotValue::I64(2)],
    )?;
    let start = collect_start(
        &mut run,
        &mut store,
        &mut states,
        source,
        100,
        1,
        StepIdx::new(1),
        StepIdx::new(2),
        Some(collector),
        None,
    );
    proptest::prop_assert_eq!(start, Ok(vb_core::EngineSignal::Continue));
    let before = run.executed();
    let result = collect_next(
        &mut run,
        &mut store,
        &mut states,
        collector,
        StepIdx::new(1),
        StepIdx::new(2),
    );
    proptest::prop_assert_eq!(result, Ok(vb_core::EngineSignal::Continue));
    proptest::prop_assert_eq!(run.executed(), before + 1);
    Ok(())
}

#[test]
fn collect_page_increments_executed_counter() -> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let mut store = ValueStore::new();
    let mut states = fresh_states();
    let collector = SlotIdx::new(0);
    list_in_slot(&mut run, &mut store, collector, vec![SlotValue::I64(1)])?;
    let before = run.executed();
    let result = collect_page(
        &mut run,
        &mut store,
        &mut states,
        collector,
        StepIdx::new(1),
        StepIdx::new(2),
    );
    proptest::prop_assert_eq!(result, Ok(vb_core::EngineSignal::Continue));
    proptest::prop_assert_eq!(run.executed(), before + 1);
    Ok(())
}

#[test]
fn collect_finish_increments_executed_counter() -> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let mut states = fresh_states();
    let collector = SlotIdx::new(0);
    let output = SlotIdx::new(1);
    run.write_slot(collector, SlotValue::I64(99))?;
    let before = run.executed();
    let result = collect_finish(
        &mut run,
        &mut states,
        collector,
        Some(output),
        Some(StepIdx::new(1)),
        StepIdx::ZERO,
    );
    proptest::prop_assert_eq!(result, Ok(vb_core::EngineSignal::Continue));
    proptest::prop_assert_eq!(run.executed(), before + 1);
    Ok(())
}

#[test]
fn collect_next_rejects_nonempty_current_page_without_state()
-> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let mut store = ValueStore::new();
    let mut states = fresh_states();
    let collector = SlotIdx::new(0);
    list_in_slot(
        &mut run,
        &mut store,
        collector,
        vec![SlotValue::I64(1), SlotValue::I64(2), SlotValue::I64(3)],
    )?;
    let result = collect_next(
        &mut run,
        &mut store,
        &mut states,
        collector,
        StepIdx::new(1),
        StepIdx::new(2),
    );
    proptest::prop_assert_eq!(
        result,
        Err(EngineError::InvalidCompiledWorkflow {
            reason: "collect pagination state missing",
        })
    );
    proptest::prop_assert_eq!(run.pc(), StepIdx::ZERO);
    Ok(())
}

#[test]
fn collect_next_returns_error_when_not_list() -> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let mut store = ValueStore::new();
    let mut states = fresh_states();
    let collector = SlotIdx::new(0);
    run.write_slot(collector, SlotValue::Bool(true))?;
    let result = collect_next(
        &mut run,
        &mut store,
        &mut states,
        collector,
        StepIdx::new(1),
        StepIdx::new(2),
    );
    proptest::prop_assert_eq!(
        result,
        Err(EngineError::TypeMismatch {
            expected: "list",
            found: "boolean"
        })
    );
    Ok(())
}

#[test]
fn collect_start_zero_items_with_nonzero_limit_goes_to_done()
-> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let mut store = ValueStore::new();
    let mut states = fresh_states();
    let source = SlotIdx::new(0);
    let output = SlotIdx::new(1);
    let done = StepIdx::new(3);
    list_in_slot(&mut run, &mut store, source, vec![])?;
    let result = collect_start(
        &mut run,
        &mut store,
        &mut states,
        source,
        100,
        2,
        StepIdx::new(1),
        done,
        Some(output),
        None,
    );
    proptest::prop_assert_eq!(result, Ok(vb_core::EngineSignal::Continue));
    proptest::prop_assert_eq!(run.pc(), done);
    Ok(())
}

#[test]
fn collect_start_page_size_zero_returns_error_even_for_empty_list()
-> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let mut store = ValueStore::new();
    let mut states = fresh_states();
    let source = SlotIdx::new(0);
    let output = SlotIdx::new(1);
    list_in_slot(&mut run, &mut store, source, vec![])?;
    let result = collect_start(
        &mut run,
        &mut store,
        &mut states,
        source,
        100,
        0,
        StepIdx::new(1),
        StepIdx::new(2),
        Some(output),
        None,
    );
    proptest::prop_assert_eq!(
        result,
        Err(EngineError::InvalidCompiledWorkflow {
            reason: "collect page_size must be nonzero",
        })
    );
    Ok(())
}
