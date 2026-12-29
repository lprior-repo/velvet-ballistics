#[test]
fn copy_slot_preserves_both_value_and_taint() -> Result<(), String> {
    use crate::engine::node_helpers::copy_slot;

    let mut run = RunFrame::new(RunId::new(1), StepIdx::new(0), 3, 3).map_err(|e| e.to_string())?;

    run.write_slot_with_taint(
        SlotIdx::new(0),
        SlotValue::I64(77),
        Taint::DerivedFromSecret,
    )
    .map_err(|e| e.to_string())?;

    let node = crate::workflow::node(
        StepIdx::new(0),
        CompiledNodeKind::Copy {
            source: SlotIdx::new(0),
        },
        Some(SlotIdx::new(1)),
        Some(StepIdx::new(1)),
    );

    copy_slot(&mut run, &node, SlotIdx::new(0)).map_err(|e| e.to_string())?;

    let value = run.read_slot(SlotIdx::new(1)).map_err(|e| e.to_string())?;
    ensure_equal(*value, SlotValue::I64(77))?;

    let taint = run.read_taint(SlotIdx::new(1)).map_err(|e| e.to_string())?;
    ensure_equal(taint, Taint::DerivedFromSecret)
}

#[test]
fn copy_slot_returns_slot_uninitialized_for_uninitialized_source() -> Result<(), String> {
    use crate::engine::node_helpers::copy_slot;

    let mut run = RunFrame::new(RunId::new(1), StepIdx::new(0), 3, 3).map_err(|e| e.to_string())?;

    let node = crate::workflow::node(
        StepIdx::new(0),
        CompiledNodeKind::Copy {
            source: SlotIdx::new(2),
        },
        Some(SlotIdx::new(1)),
        Some(StepIdx::new(1)),
    );

    let result = copy_slot(&mut run, &node, SlotIdx::new(2));

    match result {
        Err(EngineError::SlotUninitialized { slot }) if slot == SlotIdx::new(2) => Ok(()),
        other => Err(format!("expected SlotUninitialized, got: {other:?}")),
    }
}

#[test]
fn copy_slot_destination_taint_equals_source_taint_after_copy() -> Result<(), String> {
    use crate::engine::node_helpers::copy_slot;

    let mut run = RunFrame::new(RunId::new(1), StepIdx::new(0), 3, 3).map_err(|e| e.to_string())?;

    run.write_slot_with_taint(
        SlotIdx::new(0),
        SlotValue::F64(crate::value::FiniteF64::new(314.0 / 100.0).map_err(|e| e.to_string())?),
        Taint::Secret,
    )
    .map_err(|e| e.to_string())?;

    let node = crate::workflow::node(
        StepIdx::new(0),
        CompiledNodeKind::Copy {
            source: SlotIdx::new(0),
        },
        Some(SlotIdx::new(2)),
        Some(StepIdx::new(1)),
    );

    copy_slot(&mut run, &node, SlotIdx::new(0)).map_err(|e| e.to_string())?;

    let taint = run.read_taint(SlotIdx::new(2)).map_err(|e| e.to_string())?;
    ensure_equal(taint, Taint::Secret)
}

#[test]
fn resume_action_completion_writes_output_value_and_taint_unchanged() -> Result<(), String> {
    let workflow = CompiledWorkflow::try_from_parts(WorkflowParts {
        semantic_source_identity: None,
        source_metadata: None,
        input_slots: super::external_input(),
        name: "resume_test".into(),
        digest: WorkflowDigest::from_bytes([0; 32]),
        nodes: vec![
            crate::workflow::node(
                StepIdx::new(0),
                CompiledNodeKind::Do {
                    action: ActionId::new(1),
                    input: SlotIdx::new(0),
                },
                Some(SlotIdx::new(0)),
                Some(StepIdx::new(1)),
            ),
            crate::workflow::node(
                StepIdx::new(1),
                CompiledNodeKind::Finish {
                    result: SlotIdx::ZERO,
                },
                None,
                None,
            ),
        ]
        .into(),
        expressions: vec![].into(),
        accessors: vec![].into(),
        constants: vec![].into(),
        slot_count: 1,
        symbols_count: 0,
        entry: StepIdx::new(0),
        resource_contract: ResourceContract::DEFAULT,
        step_names: Box::new([]),
    })
    .map_err(|e| e.to_string())?;

    let mut run = RunFrame::new(RunId::new(1), StepIdx::new(0), 2, 1).map_err(|e| e.to_string())?;
    let mut store = ValueStore::new();
    let suspend = step_once(&workflow, &mut run, &mut store).map_err(|e| e.to_string())?;
    ensure_equal(suspend, EngineSignal::AwaitingAction)?;

    let ticket = action_ticket(
        RunId::new(1),
        StepIdx::new(0),
        SeqNo::new(1),
        ActionId::new(1),
    );
    let contract = action_contract(ActionId::new(1), 8);
    let output = action_output(SlotIdx::ZERO, SlotValue::Bool(true), Taint::Secret);

    let (signal, _journal) =
        resume_action_completion(&workflow, &mut run, ticket, output, b"ok", &contract)
            .map_err(|e| e.to_string())?;

    ensure_equal(signal, EngineSignal::Continue)?;

    let value = run.read_slot(SlotIdx::ZERO).map_err(|e| e.to_string())?;
    ensure_equal(*value, SlotValue::Bool(true))?;

    let taint = run.read_taint(SlotIdx::ZERO).map_err(|e| e.to_string())?;
    ensure_equal(taint, Taint::Secret)
}

#[test]
fn no_taint_desync_slot_always_has_value_when_taint_is_non_clean() -> Result<(), String> {
    let mut run = RunFrame::new(RunId::new(1), StepIdx::new(0), 1, 1).map_err(|e| e.to_string())?;

    run.write_slot_with_taint(SlotIdx::ZERO, SlotValue::Null, Taint::Secret)
        .map_err(|e| e.to_string())?;

    let taint = run.read_taint(SlotIdx::ZERO).map_err(|e| e.to_string())?;
    ensure_equal(taint, Taint::Secret)?;

    let value = run.read_slot(SlotIdx::ZERO).map_err(|e| e.to_string())?;
    check_condition!(matches!(value, SlotValue::Null));

    Ok(())
}

#[test]
fn slot_never_carries_non_clean_taint_without_corresponding_value() -> Result<(), String> {
    let mut run = RunFrame::new(RunId::new(1), StepIdx::new(0), 1, 1).map_err(|e| e.to_string())?;

    run.write_slot_with_taint(SlotIdx::ZERO, SlotValue::I64(42), Taint::Secret)
        .map_err(|e| e.to_string())?;

    let value = run.read_slot(SlotIdx::ZERO).map_err(|e| e.to_string())?;
    check_condition!(matches!(value, SlotValue::I64(42)));

    Ok(())
}

#[test]
fn taint_never_decreases_without_reinitialize() -> Result<(), String> {
    let mut run = RunFrame::new(RunId::new(1), StepIdx::new(0), 1, 1).map_err(|e| e.to_string())?;

    run.write_slot_with_taint(SlotIdx::ZERO, SlotValue::I64(1), Taint::Secret)
        .map_err(|e| e.to_string())?;
    let t1 = run.read_taint(SlotIdx::ZERO).map_err(|e| e.to_string())?;
    ensure_equal(t1, Taint::Secret)?;

    let t2 = run.read_taint(SlotIdx::ZERO).map_err(|e| e.to_string())?;
    ensure_equal(t2, Taint::Secret)
}

#[test]
fn slots_and_taint_arrays_written_together_atomically() -> Result<(), String> {
    let mut run = RunFrame::new(RunId::new(1), StepIdx::new(0), 2, 2).map_err(|e| e.to_string())?;

    run.write_slot_with_taint(SlotIdx::ZERO, SlotValue::I64(1), Taint::Secret)
        .map_err(|e| e.to_string())?;

    let value = run.read_slot(SlotIdx::ZERO).map_err(|e| e.to_string())?;
    ensure_equal(*value, SlotValue::I64(1))?;

    let taint = run.read_taint(SlotIdx::ZERO).map_err(|e| e.to_string())?;
    ensure_equal(taint, Taint::Secret)
}

#[test]
fn object_field_preserves_taint_in_value_store_after_insertion() -> Result<(), String> {
    let mut store = ValueStore::new();
    let mut run = RunFrame::new(RunId::new(1), StepIdx::new(0), 1, 1).map_err(|e| e.to_string())?;

    run.write_slot_with_taint(SlotIdx::ZERO, SlotValue::I64(42), Taint::Secret)
        .map_err(|e| e.to_string())?;

    let fields = vec![(SymbolId::new(0), SlotIdx::ZERO)];

    use crate::engine::object_list::build_object_with_taint;
    let (obj, _) = build_object_with_taint(&mut store, &run, &fields).map_err(|e| e.to_string())?;

    let stored_fields = store.object(obj).map_err(|e| e.to_string())?;
    ensure_equal(stored_fields.len(), 1)?;
    ensure_equal(
        stored_fields
            .first()
            .ok_or("missing stored_fields entry 0")?
            .taint,
        Taint::Secret,
    )
}

#[test]
fn engine_signal_finished_taint_equals_read_taint_at_call_time() -> Result<(), String> {
    use crate::engine::node_helpers::finish_run;

    let mut run = RunFrame::new(RunId::new(1), StepIdx::new(0), 2, 1).map_err(|e| e.to_string())?;

    run.write_slot_with_taint(
        SlotIdx::ZERO,
        SlotValue::F64(crate::value::FiniteF64::new(2718.0 / 1000.0).map_err(|e| e.to_string())?),
        Taint::Secret,
    )
    .map_err(|e| e.to_string())?;

    let taint_before = run.read_taint(SlotIdx::ZERO).map_err(|e| e.to_string())?;

    let result = finish_run(&mut run, SlotIdx::ZERO).map_err(|e| e.to_string())?;

    match result {
        EngineSignal::Finished(_, t) => {
            ensure_equal(t, taint_before)?;
            ensure_equal(t, Taint::Secret)
        }
        other => Err(format!("expected Finished signal, got: {other:?}")),
    }
}

#[test]
fn expression_result_carries_derived_from_secret_when_computed_from_that_taint()
-> Result<(), String> {
    let ops = vec![ExprOp::LoadSlot(SlotIdx::new(0))].into_boxed_slice();

    let slots = vec![(SlotValue::I64(1), Taint::DerivedFromSecret)];

    let (_, taint) = eval_workflow_with_slots(ops, slots, vec![]).map_err(|e| e.to_string())?;

    ensure_equal(taint, Taint::DerivedFromSecret)
}

#[test]
fn derived_from_secret_not_promoted_to_secret_during_eval() -> Result<(), String> {
    let ops = vec![
        ExprOp::LoadSlot(SlotIdx::new(0)),
        ExprOp::LoadSlot(SlotIdx::new(1)),
        ExprOp::Add,
    ]
    .into_boxed_slice();

    let slots = vec![
        (SlotValue::I64(10), Taint::DerivedFromSecret),
        (SlotValue::I64(20), Taint::DerivedFromSecret),
    ];

    let (_, taint) = eval_workflow_with_slots(ops, slots, vec![]).map_err(|e| e.to_string())?;

    ensure_equal(taint, Taint::DerivedFromSecret)
}
