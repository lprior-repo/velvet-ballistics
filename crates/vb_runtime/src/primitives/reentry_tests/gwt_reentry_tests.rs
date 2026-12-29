#[test]
fn gwt_re1_for_each_body_reentry_after_succeeded() -> proptest::test_runner::TestCaseResult {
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
        vec![SlotValue::I64(1), SlotValue::I64(2)],
    )?;

    for_each_start(
        &mut run,
        &mut store,
        input,
        item_slot,
        100u32,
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

    let next = for_each_next(
        &mut run,
        &mut store,
        iterator_slot,
        body,
        done,
        Some(item_slot),
    );

    proptest::prop_assert_eq!(next, Ok(vb_core::EngineSignal::Continue));
    proptest::prop_assert_eq!(run.pc(), body);
    proptest::prop_assert_eq!(*run.read_slot(item_slot)?, SlotValue::I64(2));
    proptest::prop_assert_eq!(
        run.step_state(body_step)?,
        vb_core::frame::StepState::Pending
    );
    Ok(())
}

#[test]
fn gwt_re2_reduce_body_reentry_after_succeeded() -> proptest::test_runner::TestCaseResult {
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
        vec![SlotValue::I64(10), SlotValue::I64(20), SlotValue::I64(30)],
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

    reduce_next(
        &mut run,
        &mut store,
        iterator_slot,
        accumulator,
        body,
        done,
        Some(SlotIdx::new(4)),
    )?;

    run.mark_running(body_step)?;
    run.mark_succeeded(body_step)?;
    proptest::prop_assert_eq!(
        run.step_state(body_step)?,
        vb_core::frame::StepState::Succeeded
    );

    let next = reduce_next(
        &mut run,
        &mut store,
        iterator_slot,
        accumulator,
        body,
        done,
        Some(SlotIdx::new(4)),
    );

    proptest::prop_assert_eq!(next, Ok(vb_core::EngineSignal::Continue));
    proptest::prop_assert_eq!(run.pc(), body);
    proptest::prop_assert_eq!(
        run.step_state(body_step)?,
        vb_core::frame::StepState::Pending
    );
    Ok(())
}

#[test]
fn gwt_re3_collect_page_reentry_after_succeeded() -> proptest::test_runner::TestCaseResult {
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

    let page = collect_page(
        &mut run,
        &mut store,
        &mut states,
        collector_slot,
        body,
        done,
    );

    proptest::prop_assert_eq!(page, Ok(vb_core::EngineSignal::Continue));
    proptest::prop_assert_eq!(
        run.step_state(body_step)?,
        vb_core::frame::StepState::Pending
    );
    Ok(())
}

#[test]
fn gwt_re4_repeat_attempt_reentry_after_succeeded() -> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;

    let attempt_slot = SlotIdx::new(0);
    let body = StepIdx::new(1);
    let done = StepIdx::new(2);

    repeat_start(&mut run, 3, body, done, Some(attempt_slot))?;

    let body_step = StepIdx::new(1);

    run.mark_running(body_step)?;
    run.mark_succeeded(body_step)?;
    proptest::prop_assert_eq!(
        run.step_state(body_step)?,
        vb_core::frame::StepState::Succeeded
    );

    let attempt = repeat_attempt(&mut run, attempt_slot, body, done);

    proptest::prop_assert_eq!(attempt, Ok(vb_core::EngineSignal::Continue));
    proptest::prop_assert_eq!(run.pc(), body);
    proptest::prop_assert_eq!(
        run.step_state(body_step)?,
        vb_core::frame::StepState::Pending
    );
    Ok(())
}

#[test]
fn gwt_re5_repeat_check_loops_back_after_succeeded() -> proptest::test_runner::TestCaseResult {
    let mut run = fresh_frame()?;

    let attempt_slot = SlotIdx::new(0);
    let done = StepIdx::new(2);
    let next_body = StepIdx::new(1);

    let packed: i64 = (3_i64 << 32) | 1_i64;
    run.write_slot(attempt_slot, SlotValue::I64(packed))?;

    let body_step = StepIdx::new(1);

    run.mark_running(body_step)?;
    run.mark_succeeded(body_step)?;
    proptest::prop_assert_eq!(
        run.step_state(body_step)?,
        vb_core::frame::StepState::Succeeded
    );

    let check = repeat_check(&mut run, attempt_slot, done, Some(next_body), StepIdx::ZERO);

    proptest::prop_assert_eq!(check, Ok(vb_core::EngineSignal::Continue));
    proptest::prop_assert_eq!(run.pc(), next_body);
    Ok(())
}

#[test]
fn gwt_re6_succeeded_to_running_rejected() {
    use vb_core::frame::StepState;

    let is_valid =
        vb_core::frame::is_valid_step_state_transition(StepState::Succeeded, StepState::Running);
    assert!(
        !is_valid,
        "Succeeded→Running must be invalid per VALID_TRANSITIONS"
    );

    let can_go_to_pending =
        vb_core::frame::is_valid_step_state_transition(StepState::Succeeded, StepState::Pending);
    assert!(
        can_go_to_pending,
        "Succeeded→Pending must be valid (this is why jump_to_body exists)"
    );
}

fn minimal_workflow_with_const(
    cv: i64,
) -> Result<vb_core::workflow::CompiledWorkflow, proptest::test_runner::TestCaseError> {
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
        constants: vec![ConstValue::I64(cv)].into_boxed_slice(),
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

fn decode_packed(packed: i64) -> (u16, u16) {
    let max_attempts = (packed >> 32) as u16;
    let current_attempt = (packed & 0xFFFF) as u16;
    (max_attempts, current_attempt)
}
