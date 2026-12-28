const CALLS: [&str; 4] = ["lane_owner::prefer", "lane_owner::owns", "lane_owner::active", "lane_owner::ordinary"];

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

fn find_first_success_owner(
    ctx: &FirstSuccessErrorContext<'_>,
    step: StepIdx,
) -> RuntimeEngineResult<Option<FirstSuccessTarget>> {
    let mut candidate = None;
    for raw in 0..ctx.plan.node_count() {
        let owner = StepIdx::new(raw);
        if let Some(target) = first_success_target(ctx, owner, step)?
            && candidate
                .as_ref()
                .is_none_or(|previous: &FirstSuccessTarget| {
                    lane_owner::prefer(previous.owner.get(), owner.get())
                })
        {
            candidate = Some(target);
        }
    }
    Ok(candidate)
}

fn first_success_target(
    ctx: &FirstSuccessErrorContext<'_>,
    owner: StepIdx,
    step: StepIdx,
) -> RuntimeEngineResult<Option<FirstSuccessTarget>> {
    let Some((branches, join)) = waiting_first_success(ctx, owner)? else {
        return Ok(None);
    };
    let Some((output, completed)) = group_progress(ctx, join)? else {
        return Ok(None);
    };
    Ok(active_branch(branches, join, completed, step)
        .then_some(FirstSuccessTarget { owner, output }))
}

fn waiting_first_success<'a>(
    ctx: &'a FirstSuccessErrorContext<'_>,
    owner: StepIdx,
) -> RuntimeEngineResult<Option<(&'a [StepIdx], StepIdx)>> {
    let Some(node) = ctx.plan.node(owner) else {
        return Ok(None);
    };
    let CompiledNodeKind::FirstSuccessStart { branches, join } = &node.kind else {
        return Ok(None);
    };
    if ctx
        .run
        .step_state(owner)
        .map_err(RuntimeEngineError::Core)?
        != StepState::Waiting
    {
        return Ok(None);
    }
    Ok(Some((branches, *join)))
}

fn group_progress(
    ctx: &FirstSuccessErrorContext<'_>,
    join: StepIdx,
) -> RuntimeEngineResult<Option<(vb_core::ids::SlotIdx, usize)>> {
    let Some(join_node) = ctx.plan.node(join) else {
        return Ok(None);
    };
    let Some(output) = join_node.output.slot() else {
        return Ok(None);
    };
    let completed = match ctx.run.read_slot(output) {
        Ok(SlotValue::List(list)) => ctx
            .store
            .list(*list)
            .map_err(RuntimeEngineError::Core)?
            .len(),
        _ => return Ok(None),
    };
    Ok(Some((output, completed)))
}

fn active_branch(branches: &[StepIdx], join: StepIdx, completed: usize, step: StepIdx) -> bool {
    branches.iter().enumerate().any(|(index, entry)| {
        let next = index
            .checked_add(1)
            .and_then(|next| branches.get(next))
            .copied()
            .unwrap_or(join);
        lane_owner::active(completed, index, entry.get(), step.get(), next.get())
    })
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

#[path = "crates/vb_runtime/src/engine/execute/handlers_concurrent/lanes.rs"]
mod lanes_pins {
pub(super) fn run_lane(
    ctx: &mut NodeDispatchContext<'_>,
    owner: StepIdx,
    entry: StepIdx,
    bound: usize,
) -> RuntimeEngineResult<LaneOutcome> {
    let drive_state = ctx
        .drive_state
        .as_deref_mut()
        .ok_or_else(|| invariant("concurrent lane drive state missing"))?;
    let previous = drive_state.enter_concurrent_lane(owner);
    let result = run_lane_steps(ctx, owner, entry, bound);
    let drive_state = ctx
        .drive_state
        .as_deref_mut()
        .ok_or_else(|| invariant("concurrent lane drive state missing"))?;
    drive_state.restore_concurrent_lane(previous);
    result
}

fn run_lane_steps(
    ctx: &mut NodeDispatchContext<'_>,
    owner: StepIdx,
    entry: StepIdx,
    bound: usize,
) -> RuntimeEngineResult<LaneOutcome> {
    jump(ctx.run, entry)?;
    for _ in 0..bound {
        match super::lane_step(ctx)? {
            LaneStep::Exhausted => return Ok(LaneOutcome::Exhausted),
            LaneStep::Continue => {}
            LaneStep::End(end_owner, result) => {
                if !lane_owner::owns(end_owner.get(), owner.get()) {
                    return Err(invariant("concurrent lane end owner mismatch"));
                }
                return lane_result(ctx, result);
            }
        }
    }
    Err(invariant("concurrent lane step bound exceeded"))
}

fn classify_lane_step(
    node: &CompiledNode,
    signal: &RuntimeSignal,
) -> RuntimeEngineResult<LaneStep> {
    match signal {
        RuntimeSignal::Continue => match &node.kind {
            CompiledNodeKind::ConcurrentLaneEnd { owner, result } => {
                Ok(LaneStep::End(*owner, *result))
            }
            _ => Ok(LaneStep::Continue),
        },
        RuntimeSignal::StepBudgetExhausted => Ok(LaneStep::Exhausted),
        _ => Err(invariant("concurrent lane must be a pure synchronous body")),
    }
}

fn lane_result(
    ctx: &mut NodeDispatchContext<'_>,
    result: Option<SlotIdx>,
) -> RuntimeEngineResult<LaneOutcome> {
    let Some(slot) = result else {
        return Ok(LaneOutcome::Value(None));
    };
    let value = *ctx.run.read_slot(slot).map_err(RuntimeEngineError::Core)?;
    let taint = ctx.run.read_taint(slot).map_err(RuntimeEngineError::Core)?;
    Ok(LaneOutcome::Value(Some((value, taint))))
}

pub(in crate::engine::execute) fn lane_end(
    ctx: &mut NodeDispatchContext<'_>,
    owner: StepIdx,
    result: Option<SlotIdx>,
) -> RuntimeEngineResult<RuntimeSignal> {
    let start = ctx
        .plan
        .node(owner)
        .ok_or_else(|| invariant("lane end owner missing"))?;
    if is_active_lane(ctx, owner) {
        continue_active_fixed_lane(ctx, start)?;
        return Ok(RuntimeSignal::Continue);
    }
    match &start.kind {
        CompiledNodeKind::ForEachConcurrentStart { .. } => {
            crate::engine::execute::handlers_concurrent_foreach::complete_lane(ctx, owner, result)
        }
        CompiledNodeKind::TogetherConcurrentStart { join, .. } => {
            finish_fixed_lane(ctx, owner, *join, false, result)
        }
        CompiledNodeKind::FirstSuccessStart { join, .. } => {
            finish_fixed_lane(ctx, owner, *join, true, result)
        }
        _ => Err(invariant("lane end owner is not a concurrent start")),
    }
}

fn is_active_lane(ctx: &NodeDispatchContext<'_>, owner: StepIdx) -> bool {
    ctx.drive_state
        .as_deref()
        .and_then(|state| state.active_concurrent_lane())
        .is_some_and(|active| lane_owner::owns(active.get(), owner.get()))
}

fn continue_active_fixed_lane(
    ctx: &mut NodeDispatchContext<'_>,
    start: &CompiledNode,
) -> RuntimeEngineResult<()> {
    let join = match &start.kind {
        CompiledNodeKind::TogetherConcurrentStart { join, .. }
        | CompiledNodeKind::FirstSuccessStart { join, .. } => *join,
        _ => return Err(invariant("active fixed lane owner changed kind")),
    };
    jump(ctx.run, join)
}

fn finish_fixed_lane(
    ctx: &mut NodeDispatchContext<'_>,
    owner: StepIdx,
    join: StepIdx,
    first_success: bool,
    result: Option<SlotIdx>,
) -> RuntimeEngineResult<RuntimeSignal> {
    let (value, taint) = lane_value(ctx, result)?;
    if first_success {
        return finish_first_success_lane(ctx, owner, join, value, taint);
    }
    finish_together_lane(ctx, owner, join, value, taint)
}

fn lane_value(
    ctx: &mut NodeDispatchContext<'_>,
    result: Option<SlotIdx>,
) -> RuntimeEngineResult<(SlotValue, Taint)> {
    match result {
        Some(slot) => Ok((
            *ctx.run.read_slot(slot).map_err(RuntimeEngineError::Core)?,
            ctx.run.read_taint(slot).map_err(RuntimeEngineError::Core)?,
        )),
        None => Ok((SlotValue::Null, Taint::Clean)),
    }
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

#[path = "crates/vb_runtime/src/engine/execute/handlers_concurrent_foreach/complete_lane.rs"]
mod complete_lane_pins {
fn lane_value(
    ctx: &NodeDispatchContext<'_>,
    result: Option<SlotIdx>,
) -> RuntimeEngineResult<(SlotValue, Taint)> {
    match result {
        Some(slot) => Ok((
            *ctx.run.read_slot(slot).map_err(RuntimeEngineError::Core)?,
            ctx.run.read_taint(slot).map_err(RuntimeEngineError::Core)?,
        )),
        None => Ok((SlotValue::Null, Taint::Clean)),
    }
}

}
