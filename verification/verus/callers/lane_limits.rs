const CALLS: [&str; 3] = ["lane_limits::fits", "lane_limits::pending", "lane_limits::smaller"];

#[path = "crates/vb_runtime/src/engine/execute/concurrent_support.rs"]
mod concurrent_support {
pub(super) fn check_lane_bound(
    plan: &CompiledWorkflow,
    owner: StepIdx,
    capacity: usize,
) -> RuntimeEngineResult<()> {
    let (join, maximum) = group_bounds(plan, owner)?;
    check_capacity(capacity, maximum)?;
    check_join_owner(plan, owner, join)?;
    check_frame_bound(plan, capacity)?;
    check_contract_fanout(plan, capacity)
}

fn group_bounds(plan: &CompiledWorkflow, owner: StepIdx) -> RuntimeEngineResult<(StepIdx, usize)> {
    let group = plan
        .node(owner)
        .ok_or_else(|| invariant("concurrent group owner is out of bounds"))?;
    match &group.kind {
        vb_core::CompiledNodeKind::ForEachConcurrentStart {
            at_once,
            limit,
            join,
            ..
        } => Ok((
            *join,
            lane_limits::smaller(usize::from(at_once.get()), limit.as_usize()),
        )),
        vb_core::CompiledNodeKind::TogetherConcurrentStart { branches, join }
        | vb_core::CompiledNodeKind::FirstSuccessStart { branches, join } => {
            Ok((*join, branches.len()))
        }
        _ => Err(invariant("concurrent region owner is not a group start")),
    }
}

fn check_capacity(capacity: usize, maximum: usize) -> RuntimeEngineResult<()> {
    if !lane_limits::fits(capacity, maximum) {
        return Err(invariant("concurrent lane capacity exceeds owning group"));
    }
    Ok(())
}

fn check_join_owner(
    plan: &CompiledWorkflow,
    owner: StepIdx,
    join: StepIdx,
) -> RuntimeEngineResult<()> {
    if !matches!(
        plan.node(join).map(|node| &node.kind),
        Some(vb_core::CompiledNodeKind::ConcurrentGroupJoin { owner: join_owner })
            if *join_owner == owner
    ) {
        return Err(invariant("concurrent group join owner mismatch"));
    }
    Ok(())
}

fn check_frame_bound(plan: &CompiledWorkflow, capacity: usize) -> RuntimeEngineResult<()> {
    let requirements = plan
        .concurrent_requirements()
        .ok_or_else(|| invariant("concurrent plan missing checked requirements"))?;
    let frames = usize::from(requirements.frames());
    if !lane_limits::fits(capacity.saturating_add(1), frames) {
        return Err(invariant(
            "concurrent lane capacity exceeds checked frame bound",
        ));
    }
    if requirements.groups() == 0 {
        return Err(invariant("concurrent requirements report zero groups"));
    }
    Ok(())
}

fn check_contract_fanout(plan: &CompiledWorkflow, capacity: usize) -> RuntimeEngineResult<()> {
    let fanout = usize::from(plan.resource_contract().max_fanout);
    if !lane_limits::fits(capacity, fanout) {
        return Err(invariant(
            "concurrent lane capacity exceeds contract fanout",
        ));
    }
    Ok(())
}

pub(super) fn item_value(
    store: &ValueStore,
    list_id: ListId,
    index: usize,
) -> RuntimeEngineResult<(SlotValue, Taint)> {
    let source = store.list(list_id).map_err(RuntimeEngineError::Core)?;
    let value = source
        .get(index)
        .copied()
        .ok_or_else(|| invariant("concurrent item index"))?;
    let ordinal = u32::try_from(index).map_err(|_| invariant("concurrent item ordinal"))?;
    let taint = store
        .list_item_with_taint(list_id, ordinal)
        .map_err(RuntimeEngineError::Core)?
        .1;
    Ok((value, taint))
}

}

#[path = "crates/vb_runtime/src/engine/execute/handlers_concurrent/fixed.rs"]
mod fixed {
pub(super) fn fixed_group(
    ctx: &mut NodeDispatchContext<'_>,
    branches: &[StepIdx],
    join: StepIdx,
    first_success: bool,
) -> RuntimeEngineResult<RuntimeSignal> {
    let owner = ctx.node.id;
    check_lane_bound(ctx.plan, owner, branches.len())?;
    let bound = lane_bound(ctx.plan, branches.len());
    let output = group_output(ctx.plan, join)?;
    let mut progress = group_progress(ctx, output, branches.len())?;
    let work = FixedGroupWork {
        owner,
        branches,
        join,
        bound,
        first_success,
    };
    if let Some(signal) = run_fixed_lanes(ctx, &work, &mut progress)? {
        return Ok(signal);
    }
    finish_fixed_group(ctx, &work, progress)
}

fn group_progress(
    ctx: &mut NodeDispatchContext<'_>,
    output: SlotIdx,
    branch_count: usize,
) -> RuntimeEngineResult<FixedGroupProgress> {
    let (results, taint) = group_cursor(ctx, output)?;
    let completed = ctx
        .store
        .list(results)
        .map_err(RuntimeEngineError::Core)?
        .len();
    if !lane_limits::fits(completed, branch_count) {
        return Err(invariant("concurrent group cursor exceeds branch count"));
    }
    Ok(FixedGroupProgress {
        output,
        results,
        taint,
        completed,
    })
}

fn group_cursor(
    ctx: &mut NodeDispatchContext<'_>,
    output: SlotIdx,
) -> RuntimeEngineResult<(vb_core::ids::ListId, Taint)> {
    match ctx.run.read_slot(output) {
        Ok(SlotValue::List(list)) => Ok((
            *list,
            ctx.run
                .read_taint(output)
                .map_err(RuntimeEngineError::Core)?,
        )),
        Ok(SlotValue::Null) => initialize_group_cursor(ctx, output),
        Err(EngineError::SlotUninitialized { slot }) if slot == output => {
            initialize_group_cursor(ctx, output)
        }
        Ok(_) => Err(invariant("concurrent group cursor is not a list")),
        Err(error) => Err(RuntimeEngineError::Core(error)),
    }
}

fn run_fixed_lanes(
    ctx: &mut NodeDispatchContext<'_>,
    work: &FixedGroupWork<'_>,
    progress: &mut FixedGroupProgress,
) -> RuntimeEngineResult<Option<RuntimeSignal>> {
    while lane_limits::pending(progress.completed, work.branches.len()) {
        if let Some(signal) = run_next_lane(ctx, work, progress)? {
            return Ok(Some(signal));
        }
    }
    Ok(None)
}

fn run_next_lane(
    ctx: &mut NodeDispatchContext<'_>,
    work: &FixedGroupWork<'_>,
    progress: &mut FixedGroupProgress,
) -> RuntimeEngineResult<Option<RuntimeSignal>> {
    let entry = work
        .branches
        .get(progress.completed)
        .copied()
        .ok_or_else(|| invariant("concurrent branch cursor out of bounds"))?;
    let outcome = super::run_lane(ctx, work.owner, entry, work.bound);
    record_lane_outcome(ctx, work, progress, outcome)
}

}

#[path = "crates/vb_runtime/src/engine/execute/handlers_concurrent_foreach/start.rs"]
mod start {
pub(in crate::engine::execute) fn start(
    ctx: &mut NodeDispatchContext<'_>,
) -> RuntimeEngineResult<RuntimeSignal> {
    let start = start_config(ctx.node)?;
    let source = checked_source(ctx, start)?;
    let capacity = lane_limits::smaller(
        lane_limits::smaller(usize::from(start.at_once.get()), source.count),
        start.limit.as_usize(),
    );
    check_lane_bound(ctx.plan, ctx.node.id, capacity)?;
    let taint = initialize_output(ctx, start.input, start.join)?;
    if !lane_limits::pending(0, source.count) {
        jump(ctx.run, start.join)?;
    } else {
        enter_first_item(ctx, start, source.list, taint)?;
    }
    Ok(RuntimeSignal::Continue)
}

fn checked_source(
    ctx: &NodeDispatchContext<'_>,
    start: ForEachStart,
) -> RuntimeEngineResult<ForEachSource> {
    let list = match *ctx
        .run
        .read_slot(start.input)
        .map_err(RuntimeEngineError::Core)?
    {
        SlotValue::List(list) => list,
        _ => return Err(invariant("concurrent for_each input must be a list")),
    };
    let count = ctx
        .store
        .list(list)
        .map_err(RuntimeEngineError::Core)?
        .len();
    if !lane_limits::fits(count, start.limit.as_usize()) {
        return Err(RuntimeEngineError::Core(
            EngineError::IterationLimitExceeded {
                resource: "for_each_limit",
            },
        ));
    }
    Ok(ForEachSource { list, count })
}

}

#[path = "crates/vb_runtime/src/engine/execute/handlers_concurrent_foreach/complete_lane.rs"]
mod complete_lane {
fn source_list(
    ctx: &NodeDispatchContext<'_>,
    spec: ForEachSpec,
) -> RuntimeEngineResult<(vb_core::ids::ListId, usize)> {
    let source = match *ctx
        .run
        .read_slot(spec.input)
        .map_err(RuntimeEngineError::Core)?
    {
        SlotValue::List(id) => id,
        _ => return Err(invariant("concurrent for_each input must be a list")),
    };
    let count = ctx
        .store
        .list(source)
        .map_err(RuntimeEngineError::Core)?
        .len();
    if !lane_limits::fits(count, spec.limit.as_usize()) {
        return Err(RuntimeEngineError::Core(
            EngineError::IterationLimitExceeded {
                resource: "for_each_limit",
            },
        ));
    }
    Ok((source, count))
}

fn partial_result(
    ctx: &NodeDispatchContext<'_>,
    join: StepIdx,
    count: usize,
) -> RuntimeEngineResult<(SlotIdx, vb_core::ids::ListId, usize)> {
    let output = group_output(ctx.plan, join)?;
    let current = match *ctx
        .run
        .read_slot(output)
        .map_err(RuntimeEngineError::Core)?
    {
        SlotValue::List(id) => id,
        _ => return Err(invariant("for_each partial result is not a list")),
    };
    let completed = ctx
        .store
        .list(current)
        .map_err(RuntimeEngineError::Core)?
        .len();
    if !lane_limits::pending(completed, count) {
        return Err(invariant("for_each lane completed beyond input length"));
    }
    Ok((output, current, completed))
}

fn append_lane_result(
    ctx: &mut NodeDispatchContext<'_>,
    lane: &ForEachLane,
    result: Option<SlotIdx>,
) -> RuntimeEngineResult<usize> {
    let (value, taint) = lane_value(ctx, result)?;
    append_lane_output(ctx, lane, value, taint)?;
    lane.completed
        .checked_add(1)
        .ok_or_else(|| invariant("for_each cursor overflow"))
}

fn advance_lane(
    ctx: &mut NodeDispatchContext<'_>,
    lane: ForEachLane,
    next: usize,
) -> RuntimeEngineResult<()> {
    if next == lane.count {
        return jump(ctx.run, lane.spec.join);
    }
    let (item, item_taint) = item_value(ctx.store, lane.source, next)?;
    let input_taint = ctx
        .run
        .read_taint(lane.spec.input)
        .map_err(RuntimeEngineError::Core)?;
    ctx.run
        .write_slot_with_taint(
            lane.spec.item_slot,
            item,
            join_taint(input_taint, item_taint),
        )
        .map_err(RuntimeEngineError::Core)?;
    jump(ctx.run, lane.spec.body)
}

}
