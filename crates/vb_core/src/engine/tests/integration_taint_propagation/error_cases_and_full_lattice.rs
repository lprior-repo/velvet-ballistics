#[test]
fn eval_expr_returns_slot_out_of_bounds_for_invalid_slot() -> Result<(), String> {
    let ops = vec![ExprOp::LoadSlot(SlotIdx::new(99))].into_boxed_slice();

    let slots = vec![
        (SlotValue::I64(1), Taint::Clean),
        (SlotValue::I64(2), Taint::Clean),
    ];

    let result = eval_workflow_with_slots(ops, slots, vec![]);
    match result {
        Err(EngineError::SlotOutOfBounds { slot }) if slot == SlotIdx::new(99) => Ok(()),
        other => Err(format!("expected SlotOutOfBounds, got: {other:?}")),
    }
}

#[test]
fn eval_expr_returns_slot_uninitialized_when_slot_not_written() -> Result<(), String> {
    let ops = vec![ExprOp::LoadSlot(SlotIdx::new(0))].into_boxed_slice();

    let slots: Vec<(SlotValue, Taint)> = vec![];

    let result = eval_workflow_with_slots(ops, slots, vec![]);
    match result {
        Err(EngineError::SlotUninitialized { slot }) if slot == SlotIdx::new(0) => Ok(()),
        other => Err(format!("expected SlotUninitialized, got: {other:?}")),
    }
}

#[test]
fn eval_expr_returns_expr_out_of_bounds_for_invalid_index() -> Result<(), String> {
    let ops = vec![ExprOp::LoadConst(ConstIdx::new(0))].into_boxed_slice();
    let max_stack =
        crate::workflow::check_expr_stack_bound(&ops, crate::limits::MAX_EXPRESSION_STACK)
            .map_err(|e| e.to_string())?;
    let expr = ExprProgram::try_from_parts(ops, max_stack).map_err(|e| e.to_string())?;

    let workflow = CompiledWorkflow::try_from_parts(WorkflowParts {
        semantic_source_identity: None,
        source_metadata: None,
        input_slots: super::external_input(),
        name: "expr_oob_test".into(),
        digest: WorkflowDigest::from_bytes([0; 32]),
        nodes: vec![crate::workflow::node(
            StepIdx::new(0),
            CompiledNodeKind::Finish {
                result: SlotIdx::ZERO,
            },
            None,
            None,
        )]
        .into(),
        expressions: vec![expr].into(),
        accessors: vec![].into(),
        constants: vec![ConstValue::I64(1)].into(),
        slot_count: 1,
        symbols_count: 0,
        entry: StepIdx::new(0),
        resource_contract: ResourceContract::DEFAULT,
        step_names: Box::new([]),
    })
    .map_err(|e| e.to_string())?;

    let run = RunFrame::new(RunId::new(1), StepIdx::new(0), 1, 1).map_err(|e| e.to_string())?;
    let mut store = ValueStore::new();

    let result = eval_expr_with_store(&workflow, &run, &mut store, ExprIdx::new(5));

    match result {
        Err(EngineError::ExprOutOfBounds { expr }) if expr == ExprIdx::new(5) => Ok(()),
        other => Err(format!("expected ExprOutOfBounds, got: {other:?}")),
    }
}

#[test]
fn eval_expr_returns_const_out_of_bounds() -> Result<(), String> {
    let ops = vec![ExprOp::LoadConst(ConstIdx::new(99))].into_boxed_slice();

    let slots: Vec<(SlotValue, Taint)> = vec![];

    let result = eval_workflow_with_slots(ops, slots, vec![ConstValue::I64(1)]);
    match result {
        Err(EngineError::ConstOutOfBounds { index }) if index == ConstIdx::new(99) => Ok(()),
        other => Err(format!("expected ConstOutOfBounds, got: {other:?}")),
    }
}

#[test]
fn build_object_with_taint_returns_slot_out_of_bounds() -> Result<(), String> {
    let mut store = ValueStore::new();
    let run = RunFrame::new(RunId::new(1), StepIdx::new(0), 1, 1).map_err(|e| e.to_string())?;

    let fields = vec![(SymbolId::new(0), SlotIdx::new(5))];

    use crate::engine::object_list::build_object_with_taint;
    let result = build_object_with_taint(&mut store, &run, &fields);

    match result {
        Err(EngineError::SlotOutOfBounds { slot }) if slot == SlotIdx::new(5) => Ok(()),
        other => Err(format!("expected SlotOutOfBounds, got: {other:?}")),
    }
}

#[test]
fn build_list_with_taint_returns_slot_out_of_bounds() -> Result<(), String> {
    let mut store = ValueStore::new();
    let run = RunFrame::new(RunId::new(1), StepIdx::new(0), 1, 1).map_err(|e| e.to_string())?;

    let items = vec![SlotIdx::new(5)];

    use crate::engine::object_list::build_list_with_taint;
    let result = build_list_with_taint(&mut store, &run, &items);

    match result {
        Err(EngineError::SlotOutOfBounds { slot }) if slot == SlotIdx::new(5) => Ok(()),
        other => Err(format!("expected SlotOutOfBounds, got: {other:?}")),
    }
}

#[test]
fn choose_expr_branch_returns_missing_next_step_when_no_match_and_no_otherwise()
-> Result<(), String> {
    use crate::engine::choose::choose_expr_branch;

    let expr_false =
        ExprProgram::try_from_ops(vec![ExprOp::LoadConst(ConstIdx::new(0))].into_boxed_slice())
            .map_err(crate::WorkflowError::Expression)
            .map_err(|e| e.to_string())?;

    let workflow = CompiledWorkflow::try_from_parts(WorkflowParts {
        semantic_source_identity: None,
        source_metadata: None,
        input_slots: Box::new([]),
        name: "choose_missing_test".into(),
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
                    otherwise: None.into(),
                },
                None,
                None,
            ),
            crate::workflow::node(
                StepIdx::new(1),
                CompiledNodeKind::SetConst {
                    value: ConstIdx::new(0),
                },
                Some(SlotIdx::ZERO),
                Some(StepIdx::new(2)),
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
        expressions: vec![expr_false].into(),
        accessors: vec![].into(),
        constants: vec![ConstValue::Bool(false)].into(),
        slot_count: 1,
        symbols_count: 0,
        entry: StepIdx::new(0),
        resource_contract: ResourceContract::DEFAULT,
        step_names: Box::new([]),
    })
    .map_err(|e| e.to_string())?;

    let mut run = RunFrame::new(RunId::new(1), StepIdx::new(0), 3, 1).map_err(|e| e.to_string())?;
    let mut store = ValueStore::new();

    let branches = vec![ExprBranch {
        condition: ExprIdx::new(0),
        target: StepIdx::new(1),
    }];

    let result = choose_expr_branch(&workflow, &mut run, &mut store, &branches, None);

    match result {
        Err(EngineError::MissingNextStep { .. }) => Ok(()),
        other => Err(format!("expected MissingNextStep, got: {other:?}")),
    }
}

#[test]
fn choose_slot_branch_returns_type_mismatch() -> Result<(), String> {
    use crate::engine::choose::choose_slot_branch;

    let mut run = RunFrame::new(RunId::new(1), StepIdx::new(0), 2, 1).map_err(|e| e.to_string())?;

    run.write_slot(SlotIdx::ZERO, SlotValue::I64(1))
        .map_err(|e| e.to_string())?;

    let branches = vec![SlotBranch {
        condition: SlotIdx::ZERO,
        target: StepIdx::new(1),
    }];

    let result = choose_slot_branch(&mut run, &branches, Some(StepIdx::new(2)));

    match result {
        Err(EngineError::TypeMismatch {
            expected: "boolean",
            found: "number",
        }) => Ok(()),
        other => Err(format!("expected TypeMismatch, got: {other:?}")),
    }
}

#[test]
fn finish_run_returns_slot_uninitialized_when_result_not_written() -> Result<(), String> {
    use crate::engine::node_helpers::finish_run;

    let mut run = RunFrame::new(RunId::new(1), StepIdx::new(0), 2, 1).map_err(|e| e.to_string())?;

    let result = finish_run(&mut run, SlotIdx::ZERO);

    match result {
        Err(EngineError::SlotUninitialized { slot }) if slot == SlotIdx::ZERO => Ok(()),
        other => Err(format!("expected SlotUninitialized, got: {other:?}")),
    }
}

#[test]
fn copy_slot_returns_slot_uninitialized_for_slot_zero_source() -> Result<(), String> {
    use crate::engine::node_helpers::copy_slot;

    let mut run = RunFrame::new(RunId::new(1), StepIdx::new(0), 3, 3).map_err(|e| e.to_string())?;

    let node = crate::workflow::node(
        StepIdx::new(0),
        CompiledNodeKind::Copy {
            source: SlotIdx::new(0),
        },
        Some(SlotIdx::new(1)),
        Some(StepIdx::new(1)),
    );

    let result = copy_slot(&mut run, &node, SlotIdx::new(0));

    match result {
        Err(EngineError::SlotUninitialized { slot }) if slot == SlotIdx::new(0) => Ok(()),
        other => Err(format!("expected SlotUninitialized, got: {other:?}")),
    }
}

#[test]
fn join_taint_random_absorbs_clean_and_yields_to_a_secret() {
    assert_eq!(join_taint(Taint::Random, Taint::Clean), Taint::Random);
    assert_eq!(
        join_taint(Taint::Random, Taint::DerivedFromSecret),
        Taint::DerivedFromSecret
    );
    assert_eq!(join_taint(Taint::Random, Taint::Secret), Taint::Secret);
    assert_eq!(join_taint(Taint::Random, Taint::Random), Taint::Random);
}

#[test]
fn join_taint_time_dependent_absorbs_clean_and_random_and_yields_to_a_secret() {
    assert_eq!(
        join_taint(Taint::TimeDependent, Taint::Clean),
        Taint::TimeDependent
    );
    assert_eq!(
        join_taint(Taint::TimeDependent, Taint::DerivedFromSecret),
        Taint::DerivedFromSecret
    );
    assert_eq!(
        join_taint(Taint::TimeDependent, Taint::Secret),
        Taint::Secret
    );
    assert_eq!(
        join_taint(Taint::TimeDependent, Taint::Random),
        Taint::TimeDependent
    );
    assert_eq!(
        join_taint(Taint::TimeDependent, Taint::TimeDependent),
        Taint::TimeDependent
    );
}

#[test]
fn join_taint_time_dependent_with_random_returns_time_dependent() {
    assert_eq!(
        join_taint(Taint::TimeDependent, Taint::Random),
        Taint::TimeDependent
    );
    assert_eq!(
        join_taint(Taint::Random, Taint::TimeDependent),
        Taint::TimeDependent
    );
}

#[test]
fn join_taint_lattice_order_is_total() {
    let all = [
        Taint::Clean,
        Taint::Random,
        Taint::TimeDependent,
        Taint::DerivedFromSecret,
        Taint::Secret,
    ];
    for (i, lo) in all.iter().enumerate() {
        for (j, hi) in all.iter().enumerate() {
            let result = join_taint(*lo, *hi);
            if i <= j {
                assert_eq!(
                    result, *hi,
                    "join({lo:?}, {hi:?}) must be {hi:?}, got {result:?}"
                );
            } else {
                assert_eq!(
                    result, *lo,
                    "join({lo:?}, {hi:?}) must be {lo:?}, got {result:?}"
                );
            }
        }
    }
}

#[test]
fn join_taint_is_idempotent_for_all_variants() {
    for v in [
        Taint::Clean,
        Taint::DerivedFromSecret,
        Taint::Secret,
        Taint::Random,
        Taint::TimeDependent,
    ] {
        assert_eq!(join_taint(v, v), v, "idempotent failed for {v:?}");
    }
}

#[test]
fn secret_is_lattice_top_for_all_variants() {
    for v in [
        Taint::Clean,
        Taint::DerivedFromSecret,
        Taint::Random,
        Taint::TimeDependent,
    ] {
        assert_eq!(
            join_taint(v, Taint::Secret),
            Taint::Secret,
            "Secret must absorb {v:?}"
        );
        assert_eq!(
            join_taint(Taint::Secret, v),
            Taint::Secret,
            "Secret must absorb {v:?} (reversed)"
        );
    }
}

#[test]
fn a_derived_secret_outranks_random_and_time_dependent() {
    assert_eq!(
        join_taint(Taint::DerivedFromSecret, Taint::Random),
        Taint::DerivedFromSecret,
        "DerivedFromSecret outranks Random"
    );
    assert_eq!(
        join_taint(Taint::DerivedFromSecret, Taint::TimeDependent),
        Taint::DerivedFromSecret,
        "DerivedFromSecret outranks TimeDependent"
    );
}

#[test]
fn random_sits_between_clean_and_time_dependent_in_lattice() {
    assert_eq!(join_taint(Taint::Secret, Taint::Random), Taint::Secret);
    assert_eq!(
        join_taint(Taint::Random, Taint::TimeDependent),
        Taint::TimeDependent
    );
    assert_eq!(join_taint(Taint::Clean, Taint::Random), Taint::Random);
}

#[test]
fn write_taint_can_downgrade_secret_to_clean() -> Result<(), String> {
    let mut run = RunFrame::new(RunId::new(1), StepIdx::new(0), 1, 1).map_err(|e| e.to_string())?;

    run.write_slot_with_taint(SlotIdx::ZERO, SlotValue::I64(42), Taint::Secret)
        .map_err(|e| e.to_string())?;
    let taint = run.read_taint(SlotIdx::ZERO).map_err(|e| e.to_string())?;
    ensure_equal(taint, Taint::Secret)?;

    run.write_taint(SlotIdx::ZERO, Taint::Clean)
        .map_err(|e| e.to_string())?;
    let taint = run.read_taint(SlotIdx::ZERO).map_err(|e| e.to_string())?;
    ensure_equal(taint, Taint::Clean)
}

#[test]
fn write_slot_implicitly_sets_taint_to_clean() -> Result<(), String> {
    let mut run = RunFrame::new(RunId::new(1), StepIdx::new(0), 1, 1).map_err(|e| e.to_string())?;

    run.write_slot_with_taint(SlotIdx::ZERO, SlotValue::I64(42), Taint::Secret)
        .map_err(|e| e.to_string())?;
    let taint = run.read_taint(SlotIdx::ZERO).map_err(|e| e.to_string())?;
    ensure_equal(taint, Taint::Secret)?;

    run.write_slot(SlotIdx::ZERO, SlotValue::I64(99))
        .map_err(|e| e.to_string())?;
    let taint = run.read_taint(SlotIdx::ZERO).map_err(|e| e.to_string())?;
    ensure_equal(taint, Taint::Clean)?;

    let value = run.read_slot(SlotIdx::ZERO).map_err(|e| e.to_string())?;
    ensure_equal(*value, SlotValue::I64(99))
}

#[test]
fn reinitialize_resets_time_dependent_taint_to_clean() -> Result<(), String> {
    let mut run = RunFrame::new(RunId::new(1), StepIdx::new(0), 1, 1).map_err(|e| e.to_string())?;

    run.write_slot_with_taint(SlotIdx::ZERO, SlotValue::I64(1), Taint::TimeDependent)
        .map_err(|e| e.to_string())?;

    run.reinitialize(RunId::new(2), StepIdx::new(0), 1, 1)
        .map_err(|e| e.to_string())?;

    match run.read_taint(SlotIdx::ZERO) {
        Err(EngineError::SlotUninitialized { slot }) if slot == SlotIdx::ZERO => Ok(()),
        other => Err(format!(
            "expected SlotUninitialized after reinit, got: {other:?}"
        )),
    }
}
