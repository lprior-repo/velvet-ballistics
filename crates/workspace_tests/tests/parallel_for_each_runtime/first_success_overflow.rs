use super::*;
use vb_core::replay::ReplayError;
use vb_core::replay::step::{ReplayCollectStates, replay_step_with_collect};
use vb_core::{ConstIdx, ConstValue, EngineError, ExprIdx, ExprOp, ExprProgram};
use vb_runtime::engine::RuntimeEngineError;

const FALLBACK: i64 = 42_937;

fn arithmetic(first: bool, left: i64, op: ExprOp, right: i64) -> Result<CompiledWorkflow, String> {
    let mut nodes = two_lane_nodes(first);
    nodes.get_mut(1).ok_or("first lane")?.kind = vb_core::CompiledNodeKind::EvalExpr {
        expr: ExprIdx::new(0),
    };
    let expression = ExprProgram::try_from_ops(Box::new([
        ExprOp::LoadConst(ConstIdx::new(0)),
        ExprOp::LoadConst(ConstIdx::new(2)),
        op,
    ]))
    .map_err(|e| e.to_string())?;
    concurrent_ir_with_expressions(
        "integer_lane",
        nodes,
        vec![
            ConstValue::I64(left),
            ConstValue::I64(FALLBACK),
            ConstValue::I64(right),
        ],
        vec![expression],
        3,
    )
}

fn frame(plan: &CompiledWorkflow) -> Result<RunFrame, String> {
    RunFrame::new(
        RunId::new(4),
        plan.entry(),
        plan.node_count(),
        plan.slot_count(),
    )
    .map_err(|e| e.to_string())
}

fn live(
    plan: &CompiledWorkflow,
    quantum: u64,
) -> Result<Result<RuntimeSignal, RuntimeEngineError>, String> {
    let mut run = frame(plan)?;
    let mut store = ValueStore::new();
    let mut evidence = EvidenceCollector::new();
    let mut collect = CollectStates::new();
    for _ in 0..32 {
        let outcome = drive_deterministic_full(
            plan,
            &mut run,
            &mut StepBudget::new(quantum),
            &mut store,
            &[],
            RetryPolicy::NEVER,
            &mut evidence,
            &mut collect,
            &vb_core::capability::CapabilitySet::empty(),
            1,
        );
        if outcome != Ok(RuntimeSignal::StepBudgetExhausted) {
            return Ok(outcome);
        }
    }
    Err("integer lane did not terminate".into())
}

#[test]
fn generated_integer_lane_parity() -> Result<(), String> {
    // Both signs, both sides of each overflow boundary and a zero divisor.
    let edges = [
        i64::MIN,
        i64::MIN + 1,
        -2,
        -1,
        0,
        1,
        2,
        i64::MAX - 1,
        i64::MAX,
    ];
    for left in edges {
        for right in edges {
            for (op, value) in [
                (ExprOp::Add, left.checked_add(right)),
                (ExprOp::Sub, left.checked_sub(right)),
                (ExprOp::Mul, left.checked_mul(right)),
                (ExprOp::Div, left.checked_div(right)),
            ] {
                let plan = arithmetic(true, left, op, right)?;
                let expected = value.map(SlotValue::I64).ok_or_else(|| {
                    if op == ExprOp::Div && right == 0 {
                        EngineError::DivisionByZero
                    } else {
                        EngineError::IntegerOverflow
                    }
                });
                let evaluated = vb_core::engine::eval_expr_with_store(
                    &plan,
                    &frame(&plan)?,
                    &mut ValueStore::new(),
                    ExprIdx::new(0),
                )
                .map(|(value, _)| value);
                try_assert_eq!(evaluated, expected.clone())?;
                let winner = expected.unwrap_or(SlotValue::I64(FALLBACK));
                for quantum in [1, 100] {
                    try_assert_eq!(live(&plan, quantum)?, Ok(RuntimeSignal::Finished(winner)))?;
                }
                try_assert_eq!(replay_first_success(&plan)?, winner)?;
            }
        }
    }
    Ok(())
}

#[test]
fn together_must_not_swallow_integer_overflow() -> Result<(), String> {
    let plan = arithmetic(false, i64::MIN, ExprOp::Div, -1)?;
    for quantum in [1, 100] {
        try_assert_eq!(
            live(&plan, quantum)?,
            Err(RuntimeEngineError::Core(EngineError::IntegerOverflow))
        )?;
    }
    let replay = replay_step_with_collect(
        plan.node(plan.entry()).ok_or("entry")?,
        &mut frame(&plan)?,
        &mut ValueStore::new(),
        &plan,
        &mut ReplayCollectStates::new(),
    );
    try_assert_eq!(
        replay.err(),
        Some(ReplayError::ExpressionEvalFailed {
            step: StepIdx::new(1)
        })
    )?;
    Ok(())
}
