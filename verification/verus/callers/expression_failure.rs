const CALLS: [&str; 1] = ["failure_kind::ordinary_expression"];

#[path = "crates/vb_core/src/engine/expression_failure.rs"]
mod expression_failure_pins {
#[must_use]
pub const fn is_ordinary_expression_failure(error: &EngineError) -> bool {
    let kind = match error {
        EngineError::IntegerOverflow => FailureKind::IntegerOverflow,
        EngineError::DivisionByZero => FailureKind::DivisionByZero,
        EngineError::NonFiniteNumber
        | EngineError::TypeMismatch { .. }
        | EngineError::ObjectFieldNotFound { .. }
        | EngineError::ListIndexOutOfBounds { .. }
        | EngineError::UnsupportedAccessorTraversal { .. } => FailureKind::Operand,
        _ => FailureKind::Fatal,
    };
    failure_kind::ordinary_expression(kind)
}
}

#[path = "crates/vb_core/src/numeric.rs"]
mod numeric_pins {
pub fn add(left: SlotValue, right: SlotValue) -> Result<SlotValue, NumericError> {
    match coerce_pair(left, right)? {
        NumericPair::I64(left, right) => left
            .checked_add(right)
            .map(SlotValue::I64)
            .ok_or(NumericError::Overflow),
        NumericPair::F64(left, right) => finite(left + right).map(SlotValue::F64),
    }
}
pub fn sub(left: SlotValue, right: SlotValue) -> Result<SlotValue, NumericError> {
    match coerce_pair(left, right)? {
        NumericPair::I64(left, right) => left
            .checked_sub(right)
            .map(SlotValue::I64)
            .ok_or(NumericError::Overflow),
        NumericPair::F64(left, right) => finite(left - right).map(SlotValue::F64),
    }
}
pub fn mul(left: SlotValue, right: SlotValue) -> Result<SlotValue, NumericError> {
    match coerce_pair(left, right)? {
        NumericPair::I64(left, right) => left
            .checked_mul(right)
            .map(SlotValue::I64)
            .ok_or(NumericError::Overflow),
        NumericPair::F64(left, right) => finite(left * right).map(SlotValue::F64),
    }
}
pub fn div(left: SlotValue, right: SlotValue) -> Result<SlotValue, NumericError> {
    match coerce_pair(left, right)? {
        NumericPair::I64(left, right) => {
            if right == 0 {
                return Err(NumericError::DivisionByZero);
            }
            left.checked_div(right)
                .map(SlotValue::I64)
                .ok_or(NumericError::Overflow)
        }
        NumericPair::F64(left, right) => finite(left / right).map(SlotValue::F64),
    }
}
}

#[path = "crates/vb_core/src/engine/expr_eval/ops.rs"]
mod ops_pins {
fn eval_numeric_pair(
    stack: &mut ExprStack,
    op: fn(SlotValue, SlotValue) -> Result<SlotValue, NumericError>,
) -> Result<(), EngineError> {
    let (left, right) = pop_pair(stack)?;
    push_value(stack, op(left, right).map_err(map_numeric)?)
}
fn map_numeric(error: NumericError) -> EngineError {
    match error {
        NumericError::NotNumeric { found } => EngineError::TypeMismatch {
            expected: "number",
            found,
        },
        NumericError::Overflow => EngineError::IntegerOverflow,
        NumericError::DivisionByZero => EngineError::DivisionByZero,
        NumericError::NonFinite => EngineError::NonFiniteNumber,
    }
}
fn eval_div(stack: &mut ExprStack) -> Result<(), EngineError> {
    let (left, right) = pop_pair(stack)?;
    let result = numeric::div(left, right).map_err(|error| match error {
        NumericError::Overflow => EngineError::IntegerOverflow,
        other => map_numeric(other),
    })?;
    push_value(stack, result)
}
pub(super) fn eval_expr_operator(
    op: ExprOp,
    stack: &mut ExprStack,
    store: &mut ValueStore,
) -> Result<(), EngineError> {
    match op {
        ExprOp::Contains
        | ExprOp::StartsWith
        | ExprOp::EndsWith
        | ExprOp::Has
        | ExprOp::Exists
        | ExprOp::Length
        | ExprOp::Empty
        | ExprOp::Append
        | ExprOp::AppendIf
        | ExprOp::Merge
        | ExprOp::Sum
        | ExprOp::Count
        | ExprOp::Unique => eval_collection_operator(op, stack, store),
        _ => eval_scalar_operator(op, stack),
    }
}

fn eval_collection_operator(
    op: ExprOp,
    stack: &mut ExprStack,
    store: &mut ValueStore,
) -> Result<(), EngineError> {
    match op {
        ExprOp::Contains => eval_contains(stack, store),
        ExprOp::StartsWith => eval_starts_with(stack, store),
        ExprOp::EndsWith => eval_ends_with(stack, store),
        ExprOp::Has => eval_has(stack, store),
        ExprOp::Exists => eval_exists(stack, store),
        ExprOp::Length => eval_length(stack, store),
        ExprOp::Empty => eval_empty(stack, store),
        ExprOp::Append => eval_append(stack, store),
        ExprOp::AppendIf => eval_append_if(stack, store),
        ExprOp::Merge => eval_merge(stack, store),
        ExprOp::Sum => eval_sum(stack, store),
        ExprOp::Count => eval_count(stack, store),
        ExprOp::Unique => eval_unique(stack, store),
        _ => Err(EngineError::InternalInvariantViolation {
            reason: "non-collection operator sent to collection dispatcher".into(),
        }),
    }
}

fn eval_scalar_operator(op: ExprOp, stack: &mut ExprStack) -> Result<(), EngineError> {
    match op {
        ExprOp::Eq => eval_eq(stack, true),
        ExprOp::NotEq => eval_eq(stack, false),
        ExprOp::And => eval_bool_pair(stack, |left, right| left && right),
        ExprOp::Or => eval_bool_pair(stack, |left, right| left || right),
        ExprOp::Not => eval_not(stack),
        ExprOp::Add => eval_numeric_pair(stack, numeric::add),
        ExprOp::Sub => eval_numeric_pair(stack, numeric::sub),
        ExprOp::Mul => eval_numeric_pair(stack, numeric::mul),
        ExprOp::Div => eval_div(stack),
        ExprOp::EuclidDiv => eval_numeric_pair(stack, numeric::div_euclid),
        ExprOp::EuclidRem => eval_numeric_pair(stack, numeric::rem_euclid),
        ExprOp::Gt => eval_numeric_cmp(stack, core::cmp::Ordering::is_gt),
        ExprOp::Gte => eval_numeric_cmp(stack, core::cmp::Ordering::is_ge),
        ExprOp::Lt => eval_numeric_cmp(stack, core::cmp::Ordering::is_lt),
        ExprOp::Lte => eval_numeric_cmp(stack, core::cmp::Ordering::is_le),
        ExprOp::LoadSlot(_) | ExprOp::LoadConst(_) | ExprOp::LoadAccessor(_) => {
            Err(EngineError::InternalInvariantViolation {
                reason: "load ops should be handled in eval_expr_op".into(),
            })
        }
        _ => Err(EngineError::InternalInvariantViolation {
            reason: "collection operator sent to scalar dispatcher".into(),
        }),
    }
}
}

#[path = "crates/vb_core/src/engine/expr_eval/ops_text_list.rs"]
mod ops_text_list_pins {
pub(super) fn eval_sum(stack: &mut ExprStack, store: &ValueStore) -> Result<(), EngineError> {
    let value = super::stack::pop_value(stack)?;
    let list_id = expect_list(value)?;
    let items = store
        .list_items_with_taint(list_id)
        .map_err(|_| EngineError::ListOutOfBounds { list: list_id })?;
    let mut sum: i64 = 0;
    for (item, taint) in items {
        let n = expect_i64(item)?;
        stack.join_operand_taint(taint);
        sum = sum.checked_add(n).ok_or(EngineError::IntegerOverflow)?;
    }
    push_value(stack, SlotValue::I64(sum))
}
}

#[path = "crates/vb_runtime/src/engine/execute/concurrent_support.rs"]
mod concurrent_support_pins {
pub(crate) fn ordinary_lane_failure(
    plan: &vb_core::CompiledWorkflow,
    step: StepIdx,
    error: &RuntimeEngineError,
) -> bool {
    lane_owner::ordinary(
        matches!(
            plan.node(step).map(|node| &node.kind),
            Some(vb_core::CompiledNodeKind::EvalExpr { .. })
        ),
        matches!(error, RuntimeEngineError::Core(error) if vb_core::engine::is_ordinary_expression_failure(error)),
    )
}
}

#[path = "crates/vb_runtime/src/engine/drive/loop_step/first_success_error.rs"]
mod first_success_error_pins {
pub(super) fn route_resumed_first_success_error(
    ctx: &mut FirstSuccessErrorContext<'_>,
    step: StepIdx,
    error: &RuntimeEngineError,
) -> RuntimeEngineResult<bool> {
    if !ordinary_lane_failure(ctx.plan, step, error) {
        return Ok(false);
    }
    let Some(target) = find_first_success_owner(ctx, step)? else {
        return Ok(false);
    };
    record_failed_lane(ctx, target, step)
}
}

#[path = "crates/vb_runtime/src/engine/execute/handlers_concurrent/fixed.rs"]
mod fixed_pins {
fn record_lane_outcome(
    ctx: &mut NodeDispatchContext<'_>,
    work: &FixedGroupWork<'_>,
    progress: &mut FixedGroupProgress,
    outcome: RuntimeEngineResult<LaneOutcome>,
) -> RuntimeEngineResult<Option<RuntimeSignal>> {
    match outcome {
        Ok(LaneOutcome::Exhausted) => {
            ctx.run
                .mark_waiting(work.owner)
                .map_err(RuntimeEngineError::Core)?;
            Ok(Some(RuntimeSignal::StepBudgetExhausted))
        }
        Ok(LaneOutcome::Value(lane)) if work.first_success => {
            let (value, taint) = lane.unwrap_or((SlotValue::Null, Taint::Clean));
            Ok(Some(finish_first_success(ctx, work, value, taint)?))
        }
        Ok(LaneOutcome::Value(value)) => {
            append_continuing_lane(ctx, progress, value)?;
            Ok(None)
        }
        Err(error)
            if work.first_success && ordinary_lane_failure(ctx.plan, ctx.run.pc(), &error) =>
        {
            append_continuing_lane(ctx, progress, None)?;
            Ok(None)
        }
        Err(error) => Err(error),
    }
}
}

#[path = "crates/vb_core/src/replay/mod.rs"]
mod replay_pins {
pub(crate) fn eval_expr_for_replay(
    plan: &CompiledWorkflow,
    run: &RunFrame,
    store: &mut ValueStore,
    expr: ExprIdx,
) -> Result<(SlotValue, Taint), ReplayError> {
    if plan.expression(expr).is_none() {
        return Err(ReplayError::Internal {
            reason: "expression out of bounds",
        });
    }
    crate::engine::eval_expr_with_store(plan, run, store, expr).map_err(|error| {
        if crate::engine::is_ordinary_expression_failure(&error) {
            ReplayError::ExpressionEvalFailed { step: run.pc() }
        } else {
            engine_to_replay_err(error)
        }
    })
}
}

#[path = "crates/vb_core/src/replay/step/concurrent.rs"]
mod concurrent_pins {
fn first_success_can_continue(node: Option<&CompiledNode>, error: &ReplayError) -> bool {
    matches!((node, error),
        (Some(node), ReplayError::ExpressionEvalFailed { step })
            if node.id == *step && matches!(node.kind, CompiledNodeKind::EvalExpr { .. }))
}
#[allow(clippy::too_many_arguments)]
pub(super) fn replay_fixed_concurrent_start(
    plan: &CompiledWorkflow,
    run: &mut RunFrame,
    store: &mut ValueStore,
    collect_states: &mut ReplayCollectStates,
    node: &CompiledNode,
    branches: &[StepIdx],
    join: StepIdx,
    first_success: bool,
) -> Result<ReplayAction, ReplayError> {
    let bound = lane_bound(plan, branches.len());
    let mut taint = Taint::Clean;
    let mut results = Vec::new();
    results
        .try_reserve_exact(branches.len())
        .map_err(|_| invariant("concurrent result capacity"))?;
    for entry in branches {
        match run_lane(plan, run, store, collect_states, node.id, *entry, bound) {
            Ok(lane) => {
                if first_success {
                    let (value, lane_taint) = lane.unwrap_or((SlotValue::Null, Taint::Clean));
                    return finish_value(plan, run, join, value, lane_taint);
                }
                match lane {
                    Some((value, lane_taint)) => {
                        taint = join_taint(taint, lane_taint);
                        results.push((value, lane_taint));
                    }
                    None => results.push((SlotValue::Null, Taint::Clean)),
                }
            }
            Err(error)
                if first_success && first_success_can_continue(plan.node(run.pc()), &error) => {}
            Err(error) => return Err(error),
        }
    }
    if first_success {
        return Err(invariant("first success group had no successful lane"));
    }
    finish_results(plan, run, store, join, results, taint)
}
}
