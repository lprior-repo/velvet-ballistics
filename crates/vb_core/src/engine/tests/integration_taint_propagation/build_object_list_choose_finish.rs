#[test]
fn build_object_with_taint_returns_clean_when_all_fields_clean() -> Result<(), String> {
    let mut store = ValueStore::new();
    let mut run = RunFrame::new(RunId::new(1), StepIdx::new(0), 1, 2).map_err(|e| e.to_string())?;

    run.write_slot_with_taint(SlotIdx::new(0), SlotValue::I64(1), Taint::Clean)
        .map_err(|e| e.to_string())?;
    run.write_slot_with_taint(SlotIdx::new(1), SlotValue::I64(2), Taint::Clean)
        .map_err(|e| e.to_string())?;

    let fields = vec![
        (SymbolId::new(0), SlotIdx::new(0)),
        (SymbolId::new(1), SlotIdx::new(1)),
    ];

    use crate::engine::object_list::build_object_with_taint;
    let (_, taint) =
        build_object_with_taint(&mut store, &run, &fields).map_err(|e| e.to_string())?;

    ensure_equal(taint, Taint::Clean)
}

#[test]
fn build_object_with_taint_returns_derived_from_secret_when_any_field_has_that_taint()
-> Result<(), String> {
    let mut store = ValueStore::new();
    let mut run = RunFrame::new(RunId::new(1), StepIdx::new(0), 1, 2).map_err(|e| e.to_string())?;

    run.write_slot_with_taint(SlotIdx::new(0), SlotValue::I64(1), Taint::Clean)
        .map_err(|e| e.to_string())?;
    run.write_slot_with_taint(SlotIdx::new(1), SlotValue::I64(2), Taint::DerivedFromSecret)
        .map_err(|e| e.to_string())?;

    let fields = vec![
        (SymbolId::new(0), SlotIdx::new(0)),
        (SymbolId::new(1), SlotIdx::new(1)),
    ];

    use crate::engine::object_list::build_object_with_taint;
    let (_, taint) =
        build_object_with_taint(&mut store, &run, &fields).map_err(|e| e.to_string())?;

    ensure_equal(taint, Taint::DerivedFromSecret)
}

#[test]
fn build_object_with_taint_returns_secret_when_any_field_secret() -> Result<(), String> {
    let mut store = ValueStore::new();
    let mut run = RunFrame::new(RunId::new(1), StepIdx::new(0), 1, 2).map_err(|e| e.to_string())?;

    run.write_slot_with_taint(SlotIdx::new(0), SlotValue::I64(1), Taint::Clean)
        .map_err(|e| e.to_string())?;
    run.write_slot_with_taint(SlotIdx::new(1), SlotValue::I64(2), Taint::Secret)
        .map_err(|e| e.to_string())?;

    let fields = vec![
        (SymbolId::new(0), SlotIdx::new(0)),
        (SymbolId::new(1), SlotIdx::new(1)),
    ];

    use crate::engine::object_list::build_object_with_taint;
    let (_, taint) =
        build_object_with_taint(&mut store, &run, &fields).map_err(|e| e.to_string())?;

    ensure_equal(taint, Taint::Secret)
}

#[test]
fn build_object_with_taint_joins_taint_across_fields_order_independent() -> Result<(), String> {
    let mut store = ValueStore::new();
    let mut run = RunFrame::new(RunId::new(1), StepIdx::new(0), 1, 3).map_err(|e| e.to_string())?;

    run.write_slot_with_taint(SlotIdx::new(0), SlotValue::I64(1), Taint::Secret)
        .map_err(|e| e.to_string())?;
    run.write_slot_with_taint(SlotIdx::new(1), SlotValue::I64(2), Taint::Clean)
        .map_err(|e| e.to_string())?;
    run.write_slot_with_taint(SlotIdx::new(2), SlotValue::I64(3), Taint::DerivedFromSecret)
        .map_err(|e| e.to_string())?;

    let fields = vec![
        (SymbolId::new(2), SlotIdx::new(2)),
        (SymbolId::new(0), SlotIdx::new(0)),
        (SymbolId::new(1), SlotIdx::new(1)),
    ];

    use crate::engine::object_list::build_object_with_taint;
    let (_, taint) =
        build_object_with_taint(&mut store, &run, &fields).map_err(|e| e.to_string())?;

    ensure_equal(taint, Taint::Secret)
}

#[test]
fn build_object_cannot_produce_clean_taint_from_secret_inputs() -> Result<(), String> {
    let mut store = ValueStore::new();
    let mut run = RunFrame::new(RunId::new(1), StepIdx::new(0), 1, 1).map_err(|e| e.to_string())?;

    run.write_slot_with_taint(SlotIdx::new(0), SlotValue::I64(42), Taint::Secret)
        .map_err(|e| e.to_string())?;

    let fields = vec![(SymbolId::new(0), SlotIdx::new(0))];

    use crate::engine::object_list::build_object_with_taint;
    let (_, taint) =
        build_object_with_taint(&mut store, &run, &fields).map_err(|e| e.to_string())?;

    ensure_equal(taint, Taint::Secret)
}

#[test]
fn build_list_with_taint_returns_clean_when_all_items_clean() -> Result<(), String> {
    let mut store = ValueStore::new();
    let mut run = RunFrame::new(RunId::new(1), StepIdx::new(0), 1, 2).map_err(|e| e.to_string())?;

    run.write_slot_with_taint(SlotIdx::new(0), SlotValue::I64(1), Taint::Clean)
        .map_err(|e| e.to_string())?;
    run.write_slot_with_taint(SlotIdx::new(1), SlotValue::I64(2), Taint::Clean)
        .map_err(|e| e.to_string())?;

    let items = vec![SlotIdx::new(0), SlotIdx::new(1)];

    use crate::engine::object_list::build_list_with_taint;
    let (_, taint) = build_list_with_taint(&mut store, &run, &items).map_err(|e| e.to_string())?;

    ensure_equal(taint, Taint::Clean)
}

#[test]
fn build_list_with_taint_returns_derived_from_secret_when_any_item_has_that_taint()
-> Result<(), String> {
    let mut store = ValueStore::new();
    let mut run = RunFrame::new(RunId::new(1), StepIdx::new(0), 1, 2).map_err(|e| e.to_string())?;

    run.write_slot_with_taint(SlotIdx::new(0), SlotValue::I64(1), Taint::Clean)
        .map_err(|e| e.to_string())?;
    run.write_slot_with_taint(SlotIdx::new(1), SlotValue::I64(2), Taint::DerivedFromSecret)
        .map_err(|e| e.to_string())?;

    let items = vec![SlotIdx::new(0), SlotIdx::new(1)];

    use crate::engine::object_list::build_list_with_taint;
    let (_, taint) = build_list_with_taint(&mut store, &run, &items).map_err(|e| e.to_string())?;

    ensure_equal(taint, Taint::DerivedFromSecret)
}

#[test]
fn build_list_with_taint_returns_secret_when_any_item_secret() -> Result<(), String> {
    let mut store = ValueStore::new();
    let mut run = RunFrame::new(RunId::new(1), StepIdx::new(0), 1, 2).map_err(|e| e.to_string())?;

    run.write_slot_with_taint(SlotIdx::new(0), SlotValue::I64(1), Taint::Secret)
        .map_err(|e| e.to_string())?;
    run.write_slot_with_taint(SlotIdx::new(1), SlotValue::I64(2), Taint::Clean)
        .map_err(|e| e.to_string())?;

    let items = vec![SlotIdx::new(0), SlotIdx::new(1)];

    use crate::engine::object_list::build_list_with_taint;
    let (_, taint) = build_list_with_taint(&mut store, &run, &items).map_err(|e| e.to_string())?;

    ensure_equal(taint, Taint::Secret)
}

#[test]
fn build_list_with_taint_joins_taint_across_items_order_independent() -> Result<(), String> {
    let mut store = ValueStore::new();
    let mut run = RunFrame::new(RunId::new(1), StepIdx::new(0), 1, 3).map_err(|e| e.to_string())?;

    run.write_slot_with_taint(SlotIdx::new(0), SlotValue::I64(1), Taint::Clean)
        .map_err(|e| e.to_string())?;
    run.write_slot_with_taint(SlotIdx::new(1), SlotValue::I64(2), Taint::Secret)
        .map_err(|e| e.to_string())?;
    run.write_slot_with_taint(SlotIdx::new(2), SlotValue::I64(3), Taint::DerivedFromSecret)
        .map_err(|e| e.to_string())?;

    let items = vec![SlotIdx::new(1), SlotIdx::new(2), SlotIdx::new(0)];

    use crate::engine::object_list::build_list_with_taint;
    let (_, taint) = build_list_with_taint(&mut store, &run, &items).map_err(|e| e.to_string())?;

    ensure_equal(taint, Taint::Secret)
}

#[test]
fn build_list_cannot_produce_clean_taint_from_secret_inputs() -> Result<(), String> {
    let mut store = ValueStore::new();
    let mut run = RunFrame::new(RunId::new(1), StepIdx::new(0), 1, 1).map_err(|e| e.to_string())?;

    run.write_slot_with_taint(SlotIdx::new(0), SlotValue::I64(42), Taint::Secret)
        .map_err(|e| e.to_string())?;

    let items = vec![SlotIdx::new(0)];

    use crate::engine::object_list::build_list_with_taint;
    let (_, taint) = build_list_with_taint(&mut store, &run, &items).map_err(|e| e.to_string())?;

    ensure_equal(taint, Taint::Secret)
}

#[test]
fn choose_expr_branch_does_not_accumulate_taint_from_condition() -> Result<(), String> {
    use crate::engine::choose::choose_expr_branch;
    use crate::workflow::{CompiledInputConstraint, CompiledInputSlot, InputSlotKind};
    let expr_true =
        ExprProgram::try_from_ops(vec![ExprOp::LoadSlot(SlotIdx::ZERO)].into_boxed_slice())
            .map_err(crate::WorkflowError::Expression)
            .map_err(|e| e.to_string())?;

    let workflow = CompiledWorkflow::try_from_parts(WorkflowParts {
        semantic_source_identity: None,
        source_metadata: None,
        input_slots: Box::new([CompiledInputSlot {
            slot: SlotIdx::ZERO,
            kind: InputSlotKind::Bool,
            constraint: CompiledInputConstraint::required(),
        }]),
        name: "choose_taint_test".into(),
        digest: WorkflowDigest::from_bytes([0; 32]),
        nodes: vec![
            crate::workflow::node(
                StepIdx::new(0),
                CompiledNodeKind::Choose {
                    branches: vec![ExprBranch {
                        condition: ExprIdx::new(0),
                        target: StepIdx::new(1),
                    }]
                    .into_boxed_slice(),
                    otherwise: Some(StepIdx::new(2)).into(),
                },
                None,
                None,
            ),
            crate::workflow::node(
                StepIdx::new(1),
                CompiledNodeKind::Finish {
                    result: SlotIdx::ZERO,
                },
                None,
                None,
            ),
            crate::workflow::node(
                StepIdx::new(2),
                CompiledNodeKind::Finish {
                    result: SlotIdx::ZERO,
                },
                None,
                None,
            ),
        ]
        .into(),
        expressions: vec![expr_true].into(),
        accessors: vec![].into(),
        constants: Box::new([]),
        slot_count: 1,
        symbols_count: 0,
        entry: StepIdx::new(0),
        resource_contract: ResourceContract::DEFAULT,
        step_names: Box::new([]),
    })
    .map_err(|e| e.to_string())?;

    let mut run = RunFrame::new(RunId::new(1), StepIdx::new(0), 3, 1).map_err(|e| e.to_string())?;
    let mut store = ValueStore::new();

    run.write_slot_with_taint(SlotIdx::new(0), SlotValue::Bool(true), Taint::Secret)
        .map_err(|e| e.to_string())?;

    let before = run.taint_snapshot();
    let branches = vec![ExprBranch {
        condition: ExprIdx::new(0),
        target: StepIdx::new(1),
    }];

    let result = choose_expr_branch(
        &workflow,
        &mut run,
        &mut store,
        &branches,
        Some(StepIdx::new(2)),
    )
    .map_err(|e| e.to_string())?;

    ensure_equal(result, EngineSignal::Continue)?;
    ensure_equal(run.taint_snapshot(), before)?;
    ensure_equal(run.pc(), StepIdx::new(1))
}

#[test]
fn choose_slot_branch_does_not_accumulate_taint_from_slot_reads() -> Result<(), String> {
    use crate::engine::choose::choose_slot_branch;

    let mut run = RunFrame::new(RunId::new(1), StepIdx::new(0), 2, 2).map_err(|e| e.to_string())?;

    run.write_slot_with_taint(SlotIdx::new(0), SlotValue::Bool(true), Taint::Secret)
        .map_err(|e| e.to_string())?;

    let branches = vec![SlotBranch {
        condition: SlotIdx::new(0),
        target: StepIdx::new(1),
    }];

    let result = choose_slot_branch(&mut run, &branches, Some(StepIdx::new(2)))
        .map_err(|e| e.to_string())?;

    ensure_equal(result, EngineSignal::Continue)?;
    ensure_equal(run.pc(), StepIdx::new(1))
}

#[test]
fn finish_run_returns_finished_with_exact_slot_taint() -> Result<(), String> {
    use crate::engine::node_helpers::finish_run;

    let mut run = RunFrame::new(RunId::new(1), StepIdx::new(0), 2, 2).map_err(|e| e.to_string())?;

    run.write_slot_with_taint(
        SlotIdx::new(1),
        SlotValue::I64(42),
        Taint::DerivedFromSecret,
    )
    .map_err(|e| e.to_string())?;

    let result = finish_run(&mut run, SlotIdx::new(1)).map_err(|e| e.to_string())?;

    ensure_equal(
        result,
        EngineSignal::Finished(SlotValue::I64(42), Taint::DerivedFromSecret),
    )
}

#[test]
fn finish_run_returns_slot_out_of_bounds_for_oob_result_slot() -> Result<(), String> {
    use crate::engine::node_helpers::finish_run;

    let mut run = RunFrame::new(RunId::new(1), StepIdx::new(0), 2, 2).map_err(|e| e.to_string())?;

    let result = finish_run(&mut run, SlotIdx::new(99));

    match result {
        Err(EngineError::SlotOutOfBounds { slot }) if slot == SlotIdx::new(99) => Ok(()),
        other => Err(format!("expected SlotOutOfBounds, got: {other:?}")),
    }
}

#[test]
fn finish_run_preserves_exact_taint_no_promotion_or_demotion() -> Result<(), String> {
    use crate::engine::node_helpers::finish_run;

    let mut run = RunFrame::new(RunId::new(1), StepIdx::new(0), 2, 1).map_err(|e| e.to_string())?;

    run.write_slot_with_taint(SlotIdx::ZERO, SlotValue::I64(99), Taint::DerivedFromSecret)
        .map_err(|e| e.to_string())?;

    let result = finish_run(&mut run, SlotIdx::ZERO).map_err(|e| e.to_string())?;

    ensure_equal(
        result,
        EngineSignal::Finished(SlotValue::I64(99), Taint::DerivedFromSecret),
    )
}
