#[test]
fn eval_expr_for_replay_addition() -> Result<(), CoreError> {
    let expr = make_expr_program(vec![
        ExprOp::LoadSlot(SlotIdx::new(0)),
        ExprOp::LoadSlot(SlotIdx::new(1)),
        ExprOp::Add,
    ])?;

    let plan = make_plan(
        vec![
            node(
                StepIdx::new(0),
                CompiledNodeKind::Nop,
                None,
                Some(StepIdx::new(1)),
            ),
            node(
                StepIdx::new(1),
                CompiledNodeKind::Finish {
                    result: SlotIdx::new(0),
                },
                None,
                None,
            ),
        ],
        vec![],
        vec![expr],
        vec![],
    )?;

    let mut run = make_frame(4)?;
    run.write_slot(SlotIdx::new(0), SlotValue::I64(15))?;
    run.write_slot(SlotIdx::new(1), SlotValue::I64(27))?;
    let mut store = ValueStore::new();

    let (value, _taint) = eval_expr_for_replay(&plan, &run, &mut store, ExprIdx::new(0))
        .map_err(replay_err_to_core)?;

    if value != SlotValue::I64(42) {
        return Err(CoreError::InternalInvariantViolation {
            reason: "15 + 27 should be 42".into(),
        });
    }
    Ok(())
}

#[test]
fn eval_expr_for_replay_comparison_chain() -> Result<(), CoreError> {
    let expr = make_expr_program(vec![
        ExprOp::LoadConst(ConstIdx::new(0)),
        ExprOp::LoadConst(ConstIdx::new(1)),
        ExprOp::Gt,
        ExprOp::LoadConst(ConstIdx::new(2)),
        ExprOp::LoadConst(ConstIdx::new(3)),
        ExprOp::Lt,
        ExprOp::And,
    ])?;

    let plan = make_plan(
        vec![
            node(
                StepIdx::new(0),
                CompiledNodeKind::Nop,
                None,
                Some(StepIdx::new(1)),
            ),
            node(
                StepIdx::new(1),
                CompiledNodeKind::Finish {
                    result: SlotIdx::new(0),
                },
                None,
                None,
            ),
        ],
        vec![
            ConstValue::I64(10),
            ConstValue::I64(5),
            ConstValue::I64(3),
            ConstValue::I64(8),
        ],
        vec![expr],
        vec![],
    )?;

    let run = make_frame(2)?;
    let mut store = ValueStore::new();

    let (value, _taint) = eval_expr_for_replay(&plan, &run, &mut store, ExprIdx::new(0))
        .map_err(replay_err_to_core)?;

    if value != SlotValue::Bool(true) {
        return Err(CoreError::InternalInvariantViolation {
            reason: "(10 > 5) && (3 < 8) should be true".into(),
        });
    }
    Ok(())
}

#[test]
fn eval_expr_for_replay_with_uninitialized_slot() -> Result<(), Box<dyn std::error::Error>> {
    let expr = make_expr_program(vec![ExprOp::LoadSlot(SlotIdx::new(0))])?;

    let plan = make_plan(
        vec![
            node(
                StepIdx::new(0),
                CompiledNodeKind::Nop,
                None,
                Some(StepIdx::new(1)),
            ),
            node(
                StepIdx::new(1),
                CompiledNodeKind::Finish {
                    result: SlotIdx::new(0),
                },
                None,
                None,
            ),
        ],
        vec![],
        vec![expr],
        vec![],
    )?;

    let run = make_frame(2)?;
    let mut store = ValueStore::new();

    let result = eval_expr_for_replay(&plan, &run, &mut store, ExprIdx::new(0));
    check_condition!(
        result.is_err(),
        "expression loading uninitialized slot must fail"
    );
    Ok(())
}

#[test]
fn eval_expr_for_replay_out_of_bounds_expr() -> Result<(), Box<dyn std::error::Error>> {
    let plan = make_minimal_plan_with_constants(vec![])?;
    let run = make_frame(2)?;
    let mut store = ValueStore::new();

    let result = eval_expr_for_replay(&plan, &run, &mut store, ExprIdx::new(99));
    check_condition!(
        matches!(result, Err(ReplayError::Internal { .. })),
        "out-of-bounds expression must fail"
    );
    Ok(())
}
