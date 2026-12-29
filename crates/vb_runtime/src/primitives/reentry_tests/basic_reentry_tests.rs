#[test]
fn vb_y4pa_001_for_each_two_item_reentry() -> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let mut store = ValueStore::new();

    let input = SlotIdx::new(0);
    let item_slot = SlotIdx::new(1);
    let iterator_slot = SlotIdx::new(2);
    let body = StepIdx::new(1);
    let done = StepIdx::new(2);

    list_in_slot(
        &mut run,
        &mut store,
        input,
        vec![SlotValue::I64(10), SlotValue::I64(20)],
    )?;

    let start_result = for_each_start(
        &mut run,
        &mut store,
        input,
        item_slot,
        100u32,
        body,
        done,
        Some(iterator_slot),
    );
    proptest::prop_assert_eq!(start_result, Ok(vb_core::EngineSignal::Continue));
    proptest::prop_assert_eq!(run.pc(), body);

    let body_step = StepIdx::new(1);
    run.mark_running(body_step)?;
    run.mark_succeeded(body_step)?;

    let next_result = for_each_next(
        &mut run,
        &mut store,
        iterator_slot,
        body,
        done,
        Some(item_slot),
    );

    proptest::prop_assert_eq!(next_result, Ok(vb_core::EngineSignal::Continue));
    proptest::prop_assert_eq!(run.pc(), body);

    proptest::prop_assert_eq!(*run.read_slot(item_slot)?, SlotValue::I64(20));
    Ok(())
}

#[test]
fn vb_y4pa_002_reduce_reentry() -> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let mut store = ValueStore::new();

    let input = SlotIdx::new(0);
    let accumulator = SlotIdx::new(1);
    let iterator_slot = SlotIdx::new(3);
    let body = StepIdx::new(1);
    let done = StepIdx::new(2);

    list_in_slot(
        &mut run,
        &mut store,
        input,
        vec![SlotValue::I64(5), SlotValue::I64(6)],
    )?;

    let plan = minimal_workflow()?;
    let start_result = reduce_start(
        &plan,
        &mut run,
        &mut store,
        input,
        accumulator,
        vb_core::ids::ConstIdx::new(0),
        65_535,
        body,
        done,
        Some(iterator_slot),
    );
    proptest::prop_assert_eq!(start_result, Ok(vb_core::EngineSignal::Continue));

    let body_step = StepIdx::new(1);
    run.mark_running(body_step)?;
    run.mark_succeeded(body_step)?;

    let next_result = reduce_next(
        &mut run,
        &mut store,
        iterator_slot,
        accumulator,
        body,
        done,
        Some(SlotIdx::new(4)),
    );

    proptest::prop_assert_eq!(next_result, Ok(vb_core::EngineSignal::Continue));
    proptest::prop_assert_eq!(run.pc(), body);
    Ok(())
}

#[test]
fn vb_y4pa_003_collect_next_reentry() -> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let mut store = ValueStore::new();
    let mut states = CollectStates::new();

    let source = SlotIdx::new(0);
    let collector_slot = SlotIdx::new(1);
    let body = StepIdx::new(1);
    let done = StepIdx::new(2);

    list_in_slot(
        &mut run,
        &mut store,
        source,
        vec![
            SlotValue::I64(10),
            SlotValue::I64(20),
            SlotValue::I64(30),
            SlotValue::I64(40),
        ],
    )?;

    let start_result = collect_start(
        &mut run,
        &mut store,
        &mut states,
        source,
        100,
        2,
        body,
        done,
        Some(collector_slot),
        None,
    );
    proptest::prop_assert_eq!(start_result, Ok(vb_core::EngineSignal::Continue));

    let body_step = StepIdx::new(1);
    run.mark_running(body_step)?;
    run.mark_succeeded(body_step)?;

    let next_result = collect_next(
        &mut run,
        &mut store,
        &mut states,
        collector_slot,
        body,
        done,
    );

    proptest::prop_assert_eq!(next_result, Ok(vb_core::EngineSignal::Continue));
    proptest::prop_assert_eq!(run.pc(), body);
    Ok(())
}

#[test]
fn vb_y4pa_004_collect_page_reentry() -> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let mut store = ValueStore::new();
    let mut states = CollectStates::new();

    let source = SlotIdx::new(0);
    let collector_slot = SlotIdx::new(1);
    let body = StepIdx::new(1);
    let done = StepIdx::new(2);

    list_in_slot(
        &mut run,
        &mut store,
        source,
        vec![SlotValue::I64(10), SlotValue::I64(20)],
    )?;

    let _ = collect_start(
        &mut run,
        &mut store,
        &mut states,
        source,
        100,
        2,
        body,
        done,
        Some(collector_slot),
        None,
    );

    let body_step = StepIdx::new(1);
    run.mark_running(body_step)?;
    run.mark_succeeded(body_step)?;

    let page_result = collect_page(
        &mut run,
        &mut store,
        &mut states,
        collector_slot,
        body,
        done,
    );

    proptest::prop_assert_eq!(page_result, Ok(vb_core::EngineSignal::Continue));
    Ok(())
}

#[test]
fn vb_y4pa_005_repeat_attempt_reentry() -> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;

    let attempt_slot = SlotIdx::new(0);
    let body = StepIdx::new(1);
    let done = StepIdx::new(2);

    let start_result = repeat_start(&mut run, 3, body, done, Some(attempt_slot));
    proptest::prop_assert_eq!(start_result, Ok(vb_core::EngineSignal::Continue));

    let body_step = StepIdx::new(1);
    run.mark_running(body_step)?;
    run.mark_succeeded(body_step)?;

    let attempt_result = repeat_attempt(&mut run, attempt_slot, body, done);

    proptest::prop_assert_eq!(attempt_result, Ok(vb_core::EngineSignal::Continue));
    proptest::prop_assert_eq!(run.pc(), body);
    Ok(())
}

#[test]
fn vb_y4pa_006_repeat_check_reentry() -> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;

    let attempt_slot = SlotIdx::new(0);
    let done = StepIdx::new(2);
    let next_body = StepIdx::new(1);

    let packed: i64 = (3_i64 << 32) | 1_i64;
    run.write_slot(attempt_slot, SlotValue::I64(packed))?;

    let body_step = StepIdx::new(1);
    run.mark_running(body_step)?;
    run.mark_succeeded(body_step)?;

    let check_result = repeat_check(&mut run, attempt_slot, done, Some(next_body), StepIdx::ZERO);

    proptest::prop_assert_eq!(check_result, Ok(vb_core::EngineSignal::Continue));
    proptest::prop_assert_eq!(run.pc(), next_body);
    Ok(())
}

fn minimal_workflow()
-> Result<vb_core::workflow::CompiledWorkflow, proptest::test_runner::TestCaseError> {
    use vb_core::value::ConstValue;
    use vb_core::workflow::{
        CompiledNodeKind, CompiledWorkflow, ResourceContract, WorkflowParts, node,
    };

    let parts = WorkflowParts {
        semantic_source_identity: None,
        source_metadata: None,
        name: Box::from("reentry_test"),
        digest: vb_core::ids::WorkflowDigest::from_bytes([7; 32]),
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
        constants: vec![ConstValue::I64(0)].into_boxed_slice(),
        slot_count: 10,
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
fn tc005_for_each_three_item_reentry() -> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let mut store = ValueStore::new();

    let input = SlotIdx::new(0);
    let item_slot = SlotIdx::new(1);
    let iterator_slot = SlotIdx::new(2);
    let body = StepIdx::new(1);
    let done = StepIdx::new(2);

    list_in_slot(
        &mut run,
        &mut store,
        input,
        vec![SlotValue::I64(10), SlotValue::I64(20), SlotValue::I64(30)],
    )?;

    let start_result = for_each_start(
        &mut run,
        &mut store,
        input,
        item_slot,
        100u32,
        body,
        done,
        Some(iterator_slot),
    );
    proptest::prop_assert_eq!(start_result, Ok(vb_core::EngineSignal::Continue));
    proptest::prop_assert_eq!(run.pc(), body);
    proptest::prop_assert_eq!(*run.read_slot(item_slot)?, SlotValue::I64(10));

    let body_step = StepIdx::new(1);
    run.mark_running(body_step)?;
    run.mark_succeeded(body_step)?;

    let next1 = for_each_next(
        &mut run,
        &mut store,
        iterator_slot,
        body,
        done,
        Some(item_slot),
    );
    proptest::prop_assert_eq!(next1, Ok(vb_core::EngineSignal::Continue));
    proptest::prop_assert_eq!(run.pc(), body);
    proptest::prop_assert_eq!(*run.read_slot(item_slot)?, SlotValue::I64(20));

    run.mark_running(body_step)?;
    run.mark_succeeded(body_step)?;

    let next2 = for_each_next(
        &mut run,
        &mut store,
        iterator_slot,
        body,
        done,
        Some(item_slot),
    );
    proptest::prop_assert_eq!(next2, Ok(vb_core::EngineSignal::Continue));
    proptest::prop_assert_eq!(run.pc(), body);
    proptest::prop_assert_eq!(*run.read_slot(item_slot)?, SlotValue::I64(30));

    run.mark_running(body_step)?;
    run.mark_succeeded(body_step)?;

    let next_done = for_each_next(
        &mut run,
        &mut store,
        iterator_slot,
        body,
        done,
        Some(item_slot),
    );
    proptest::prop_assert_eq!(next_done, Ok(vb_core::EngineSignal::Continue));
    proptest::prop_assert_eq!(run.pc(), done);
    Ok(())
}

#[test]
fn tc006_for_each_empty_list_does_not_reenter() -> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let mut store = ValueStore::new();

    let input = SlotIdx::new(0);
    let item_slot = SlotIdx::new(1);
    let iterator_slot = SlotIdx::new(2);
    let body = StepIdx::new(1);
    let done = StepIdx::new(2);

    list_in_slot(&mut run, &mut store, input, vec![])?;

    let start_result = for_each_start(
        &mut run,
        &mut store,
        input,
        item_slot,
        100u32,
        body,
        done,
        Some(iterator_slot),
    );
    proptest::prop_assert_eq!(start_result, Ok(vb_core::EngineSignal::Continue));
    proptest::prop_assert_eq!(run.pc(), done);

    proptest::prop_assert_eq!(run.step_state(body)?, vb_core::frame::StepState::Pending);
    Ok(())
}

#[test]
fn tc007_reduce_three_item_accumulator() -> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let mut store = ValueStore::new();

    let input = SlotIdx::new(0);
    let accumulator = SlotIdx::new(1);
    let iterator_slot = SlotIdx::new(3);
    let body = StepIdx::new(1);
    let done = StepIdx::new(2);

    list_in_slot(
        &mut run,
        &mut store,
        input,
        vec![SlotValue::I64(1), SlotValue::I64(2), SlotValue::I64(3)],
    )?;

    let plan = minimal_workflow_with_const(0i64)?;
    let start_result = reduce_start(
        &plan,
        &mut run,
        &mut store,
        input,
        accumulator,
        vb_core::ids::ConstIdx::new(0),
        65_535,
        body,
        done,
        Some(iterator_slot),
    );
    proptest::prop_assert_eq!(start_result, Ok(vb_core::EngineSignal::Continue));

    let body_step = StepIdx::new(1);
    run.mark_running(body_step)?;
    run.mark_succeeded(body_step)?;

    let next1 = reduce_next(
        &mut run,
        &mut store,
        iterator_slot,
        accumulator,
        body,
        done,
        Some(SlotIdx::new(4)),
    );
    proptest::prop_assert_eq!(next1, Ok(vb_core::EngineSignal::Continue));
    proptest::prop_assert_eq!(run.pc(), body);

    run.mark_running(body_step)?;
    run.mark_succeeded(body_step)?;

    let next2 = reduce_next(
        &mut run,
        &mut store,
        iterator_slot,
        accumulator,
        body,
        done,
        Some(SlotIdx::new(4)),
    );
    proptest::prop_assert_eq!(next2, Ok(vb_core::EngineSignal::Continue));
    proptest::prop_assert_eq!(run.pc(), body);

    run.mark_running(body_step)?;
    run.mark_succeeded(body_step)?;

    let done_result = reduce_next(
        &mut run,
        &mut store,
        iterator_slot,
        accumulator,
        body,
        done,
        Some(SlotIdx::new(4)),
    );
    proptest::prop_assert_eq!(done_result, Ok(vb_core::EngineSignal::Continue));
    proptest::prop_assert_eq!(run.pc(), done);
    Ok(())
}

#[test]
fn tc008_reduce_body_succeeded_resets_on_reentry() -> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let mut store = ValueStore::new();

    let input = SlotIdx::new(0);
    let accumulator = SlotIdx::new(1);
    let iterator_slot = SlotIdx::new(3);
    let body = StepIdx::new(1);
    let done = StepIdx::new(2);

    list_in_slot(
        &mut run,
        &mut store,
        input,
        vec![SlotValue::I64(5), SlotValue::I64(6)],
    )?;

    let plan = minimal_workflow_with_const(0i64)?;
    reduce_start(
        &plan,
        &mut run,
        &mut store,
        input,
        accumulator,
        vb_core::ids::ConstIdx::new(0),
        65_535,
        body,
        done,
        Some(iterator_slot),
    )?;

    let body_step = StepIdx::new(1);
    run.mark_running(body_step)?;
    run.mark_succeeded(body_step)?;

    proptest::prop_assert_eq!(
        run.step_state(body_step)?,
        vb_core::frame::StepState::Succeeded
    );

    let next_result = reduce_next(
        &mut run,
        &mut store,
        iterator_slot,
        accumulator,
        body,
        done,
        Some(SlotIdx::new(4)),
    );
    proptest::prop_assert_eq!(next_result, Ok(vb_core::EngineSignal::Continue));
    proptest::prop_assert_eq!(run.pc(), body);
    Ok(())
}

#[test]
fn tc009_collect_four_page_reentry() -> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let mut store = ValueStore::new();
    let mut states = CollectStates::new();

    let source = SlotIdx::new(0);
    let collector_slot = SlotIdx::new(1);
    let body = StepIdx::new(1);
    let done = StepIdx::new(2);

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
            SlotValue::I64(6),
            SlotValue::I64(7),
            SlotValue::I64(8),
        ],
    )?;

    let start_result = collect_start(
        &mut run,
        &mut store,
        &mut states,
        source,
        100,
        2,
        body,
        done,
        Some(collector_slot),
        None,
    );
    proptest::prop_assert_eq!(start_result, Ok(vb_core::EngineSignal::Continue));

    let body_step = StepIdx::new(1);

    for _page in 0..3 {
        run.mark_running(body_step)?;
        run.mark_succeeded(body_step)?;

        let next = collect_next(
            &mut run,
            &mut store,
            &mut states,
            collector_slot,
            body,
            done,
        );
        proptest::prop_assert_eq!(next, Ok(vb_core::EngineSignal::Continue));
        proptest::prop_assert_eq!(run.pc(), body);
    }

    run.mark_running(body_step)?;
    run.mark_succeeded(body_step)?;

    let final_next = collect_next(
        &mut run,
        &mut store,
        &mut states,
        collector_slot,
        body,
        done,
    );
    proptest::prop_assert_eq!(final_next, Ok(vb_core::EngineSignal::Continue));
    proptest::prop_assert_eq!(run.pc(), done);
    Ok(())
}

#[test]
fn tc010_collect_page_body_succeeded_resets() -> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let mut store = ValueStore::new();
    let mut states = CollectStates::new();

    let source = SlotIdx::new(0);
    let collector_slot = SlotIdx::new(1);
    let body = StepIdx::new(1);
    let done = StepIdx::new(2);

    list_in_slot(
        &mut run,
        &mut store,
        source,
        vec![
            SlotValue::I64(10),
            SlotValue::I64(20),
            SlotValue::I64(30),
            SlotValue::I64(40),
        ],
    )?;

    collect_start(
        &mut run,
        &mut store,
        &mut states,
        source,
        100,
        2,
        body,
        done,
        Some(collector_slot),
        None,
    )?;

    let body_step = StepIdx::new(1);
    run.mark_running(body_step)?;
    run.mark_succeeded(body_step)?;
    proptest::prop_assert_eq!(
        run.step_state(body_step)?,
        vb_core::frame::StepState::Succeeded
    );

    let page_result = collect_page(
        &mut run,
        &mut store,
        &mut states,
        collector_slot,
        body,
        done,
    );
    proptest::prop_assert_eq!(page_result, Ok(vb_core::EngineSignal::Continue));
    proptest::prop_assert_eq!(
        run.step_state(body_step)?,
        vb_core::frame::StepState::Pending
    );
    Ok(())
}

#[test]
fn tc011_repeat_max_attempts_exhausted() -> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;

    let attempt_slot = SlotIdx::new(0);
    let done = StepIdx::new(2);
    let next_body = StepIdx::new(1);

    let packed: i64 = (3_i64 << 32) | 2_i64;
    run.write_slot(attempt_slot, SlotValue::I64(packed))?;

    let body_step = StepIdx::new(1);
    run.mark_running(body_step)?;
    run.mark_succeeded(body_step)?;

    let check_result = repeat_check(&mut run, attempt_slot, done, Some(next_body), StepIdx::ZERO);
    proptest::prop_assert_eq!(check_result, Ok(vb_core::EngineSignal::Continue));
    proptest::prop_assert_eq!(run.pc(), done);

    let updated = match *run.read_slot(attempt_slot)? {
        SlotValue::I64(v) => v,
        _ => return Err(proptest::test_runner::TestCaseError::fail("expected I64")),
    };
    let (_, current) = decode_packed(updated);
    proptest::prop_assert_eq!(current, 3);
    Ok(())
}

#[test]
fn tc012_repeat_body_state_resets_on_each_attempt() -> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;

    let attempt_slot = SlotIdx::new(0);
    let body = StepIdx::new(1);
    let done = StepIdx::new(2);

    let start_result = repeat_start(&mut run, 3, body, done, Some(attempt_slot));
    proptest::prop_assert_eq!(start_result, Ok(vb_core::EngineSignal::Continue));

    let body_step = StepIdx::new(1);

    for _attempt in 0..3 {
        run.mark_running(body_step)?;
        run.mark_succeeded(body_step)?;

        let attempt_result = repeat_attempt(&mut run, attempt_slot, body, done);
        proptest::prop_assert_eq!(attempt_result, Ok(vb_core::EngineSignal::Continue));
        proptest::prop_assert_eq!(run.pc(), body);
    }
    Ok(())
}

#[test]
fn tc013_for_each_next_jumps_to_done_when_iterator_empty() -> proptest::test_runner::TestCaseResult
{
    let mut run = fresh_frame()?;
    let mut store = ValueStore::new();

    let iterator_slot = SlotIdx::new(0);
    let item_slot = SlotIdx::new(1);
    let body = StepIdx::new(1);
    let done = StepIdx::new(2);

    list_in_slot(&mut run, &mut store, iterator_slot, vec![])?;

    let body_step = StepIdx::new(1);
    run.mark_succeeded(body_step)?;

    let result = for_each_next(
        &mut run,
        &mut store,
        iterator_slot,
        body,
        done,
        Some(item_slot),
    );

    proptest::prop_assert_eq!(result, Ok(vb_core::EngineSignal::Continue));
    proptest::prop_assert_eq!(run.pc(), done);
    Ok(())
}

#[test]
fn tc014_reduce_next_rejects_empty_iterator_state() -> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;
    let mut store = ValueStore::new();

    let iterator_slot = SlotIdx::new(0);
    let accumulator = SlotIdx::new(1);
    let body = StepIdx::new(1);
    let done = StepIdx::new(2);

    list_in_slot(&mut run, &mut store, iterator_slot, vec![])?;
    let before = run.pc();

    let result = reduce_next(
        &mut run,
        &mut store,
        iterator_slot,
        accumulator,
        body,
        done,
        Some(SlotIdx::new(2)),
    );

    proptest::prop_assert_eq!(
        result,
        Err(vb_core::EngineError::InternalInvariantViolation {
            reason: "iterator state must be a 2-element list".into()
        })
    );
    proptest::prop_assert_eq!(run.pc(), before);
    Ok(())
}
