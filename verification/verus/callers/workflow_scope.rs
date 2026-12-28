const CALLS: [&str; 5] = ["scope_policy::same_lane", "scope_policy::belongs", "scope_policy::covered", "scope_policy::ready", "scope_policy::needs_backedge"];

#[path = "crates/vb_core/src/workflow/concurrent/cursor.rs"]
mod cursor {
pub(super) fn same_context(
    map: Option<&[LaneOwner]>,
    owner: StepIdx,
    writer: StepIdx,
) -> Result<bool, WorkflowError> {
    match map {
        None => Ok(true),
        Some(m) => {
            let a = m
                .get(owner.as_usize())
                .ok_or(WorkflowError::StepOutOfBounds { step: owner })?;
            let b = m
                .get(writer.as_usize())
                .ok_or(WorkflowError::StepOutOfBounds { step: writer })?;
            match (a, b) {
                (None, None) => Ok(true),
                (Some(x), Some(y)) => Ok(super::scope_policy::same_lane(
                    x.0.get(),
                    x.1.get(),
                    y.0.get(),
                    y.1.get(),
                )),
                _ => Ok(false),
            }
        }
    }
}
}

#[path = "crates/vb_core/src/workflow/concurrent/ownership.rs"]
mod ownership {
fn assign(
    map: &mut [LaneOwner],
    step: StepIdx,
    owner: StepIdx,
    entry: StepIdx,
) -> Result<(), WorkflowError> {
    let cell = map
        .get_mut(step.as_usize())
        .ok_or(WorkflowError::StepOutOfBounds { step })?;
    if cell.is_some_and(|prior| {
        !super::scope_policy::same_lane(prior.0.get(), prior.1.get(), owner.get(), entry.get())
    }) {
        return Err(WorkflowError::LoopRegionCrossing {
            control: owner,
            from: entry,
            to: step,
        });
    }
    *cell = Some((owner, entry));
    Ok(())
}
fn covered_join(
    parts: &WorkflowParts,
    map: &[LaneOwner],
    seen: &[bool],
    node: &CompiledNode,
) -> Result<bool, WorkflowError> {
    let group_step = match &node.kind {
        K::ConcurrentGroupJoin { owner } => *owner,
        _ => return Ok(false),
    };
    super::concurrent_pair::validate_concurrent_pair(parts, group_step)?;
    let src = super::concurrent_pair::at(parts, group_step)?;
    let (_, join) = super::concurrent_lane_walk::entries(src)?;
    Ok(super::scope_policy::covered(
        join == node.id,
        map.get(group_step.as_usize()) == Some(&None),
        seen.get(group_step.as_usize()).copied() == Some(true),
    ))
}
fn check_root_scope(
    map: &[LaneOwner],
    from: Option<StepIdx>,
    target: StepIdx,
    w: &RootWalk<'_>,
) -> Result<(), WorkflowError> {
    let scope = map
        .get(target.as_usize())
        .copied()
        .ok_or(WorkflowError::StepOutOfBounds { step: target })?;
    if let Some((owner, _)) = scope {
        return Err(WorkflowError::LoopRegionCrossing {
            control: owner,
            from: from.map_or(target, |s| s),
            to: target,
        });
    }
    if let Some(origin) = from
        && super::scope_policy::needs_backedge(origin.get(), target.get())
        && !super::concurrent_backedges::known(w.legacy, &w.seen, origin, target)
    {
        return Err(WorkflowError::LoopRegionUnsupported {
            control: origin,
            step: origin,
        });
    }
    Ok(())
}
}

#[path = "crates/vb_core/src/workflow/slot_flow/concurrent/layout.rs"]
mod layout {
fn map_owner(
    layout: &Layout<'_>,
    entry_frames: &[Option<usize>],
    scope: LaneOwner,
) -> FlowResult<usize> {
    let Some((owner, entry)) = scope else {
        return Ok(0);
    };
    let frame = entry_frames
        .get(entry.as_usize())
        .and_then(|v| *v)
        .ok_or_else(|| invalid(entry))?;
    if !layout
        .scopes
        .get(frame)
        .and_then(|s| *s)
        .is_some_and(|(o, e)| {
            crate::workflow::scope_policy::same_lane(o.get(), e.get(), owner.get(), entry.get())
        })
    {
        return Err(invalid(entry));
    }
    Ok(frame)
}
}

#[path = "crates/vb_core/src/workflow/slot_flow/concurrent/fork.rs"]
mod fork {
fn seed(
    solver: &mut Solver<'_>,
    node: &CompiledNode,
    child: usize,
    input: &[Fact],
) -> FlowResult<()> {
    let owner = solver.layout.scope(child)?;
    let (owner_id, entry) = match owner {
        Some(o) => o,
        None => return Err(invalid(node.id)),
    };
    if !crate::workflow::scope_policy::belongs(owner_id.get(), node.id.get()) {
        return Err(invalid(node.id));
    }

    let seed_state = select_seed(solver, node, input)?;
    solver
        .store
        .propagate(child, entry, seed_state, &mut solver.budget)?;

    Ok(())
}
}

#[path = "crates/vb_core/src/workflow/slot_flow/concurrent/dispatch.rs"]
mod dispatch {
fn end(
    solver: &mut Solver<'_>,
    frame: usize,
    node: &CompiledNode,
    input: &[Fact],
) -> FlowResult<()> {
    let owner = match node.kind {
        K::ConcurrentLaneEnd { owner, .. } => owner,
        _ => return Err(invalid(node.id)),
    };

    let scope = solver.layout.scope(frame)?;
    if !scope.is_some_and(|(o, _)| crate::workflow::scope_policy::belongs(o.get(), owner.get())) {
        return Err(invalid(node.id));
    }

    let group = solver.layout.group(owner)?;
    let result = values::lane_result(node, input, false)?;

    let changed = observe(solver, group, result)?;

    if changed {
        let region = solver.layout.regions.get(group).ok_or_else(capacity)?;
        let parent_frame = solver.layout.frame(region.owner)?;
        solver.store.schedule(parent_frame, region.join)?;
    }

    Ok(())
}
pub(super) fn output(
    solver: &Solver<'_>,
    node: &CompiledNode,
    input: &[Fact],
) -> FlowResult<Option<Facts>> {
    let owner = match node.kind {
        K::ConcurrentGroupJoin { owner } => owner,
        _ => return Err(invalid(node.id)),
    };

    let group = solver.layout.group(owner)?;
    let region = solver.layout.regions.get(group).ok_or_else(capacity)?;
    if region.join != node.id {
        return Err(invalid(node.id));
    }

    let successful = solver.results.get(group).copied().ok_or_else(capacity)?;

    if !crate::workflow::scope_policy::ready(
        matches!(region.mode, GroupMode::FirstSuccess),
        successful.is_some(),
    ) {
        return Ok(None);
    }

    let owner_node = solver
        .parts
        .nodes
        .get(owner.as_usize())
        .ok_or_else(|| invalid(owner))?;
    let value = values::join_value(owner_node, successful)?;
    Ok(Some(values::parent_after_join(input, node, value)?))
}
}

#[path = "crates/vb_core/src/workflow/concurrent/backedges.rs"]
mod backedges {
fn check_join(
    parts: &WorkflowParts,
    node: &CompiledNode,
    owner: StepIdx,
) -> Result<(), WorkflowError> {
    super::concurrent_pair::validate_concurrent_pair(parts, owner)?;
    let source = super::concurrent_pair::at(parts, owner)?;
    let (_, join) = super::concurrent_lane_walk::entries(source)?;
    if !super::scope_policy::belongs(join.get(), node.id.get()) {
        return Err(WorkflowError::LoopRegionUnpaired { control: node.id });
    }
    Ok(())
}
}

#[path = "crates/vb_core/src/workflow/loop_regions/edges.rs"]
mod edges {
fn validate_edge(
    parts: &WorkflowParts,
    region: CompiledLoopRegion,
    regions: &[Option<CompiledLoopRegion>],
    node: &CompiledNode,
    to: StepIdx,
    origin: EdgeOrigin,
) -> Result<(), WorkflowError> {
    let from = node.id;
    let invalid = match (region.contains(from), region.contains(to)) {
        (false, true) => !super::super::loop_policy::enters(
            origin == EdgeOrigin::Kind,
            from == region.start,
            to == region.body,
        ),
        (true, false) => !super::super::loop_policy::exits(
            to == region.done,
            is_finish(parts, to),
            origin == EdgeOrigin::Error,
            to > region.control,
        ),
        (true, true) => {
            super::super::scope_policy::needs_backedge(from.get(), to.get())
                && !owned_backedge(region, regions, node, to, origin)
        }
        (false, false) => false,
    };
    if invalid {
        Err(crossing(region, from, to))
    } else {
        Ok(())
    }
}
}

#[path = "crates/vb_core/src/workflow/compiled.rs"]
mod compiled {
pub(crate) fn resolved_error_slot(nodes: &[CompiledNode], node: &CompiledNode) -> Option<SlotIdx> {
    node.routing.error.error_slot().or_else(|| {
        nodes.iter().find(|candidate| {
            matches!(candidate.kind, CompiledNodeKind::ErrorHandler { body, .. } if super::scope_policy::belongs(body.get(), node.id.get()))
        }).and_then(|wrapper| wrapper.routing.error.error_slot())
    })
}
}

#[path = "crates/vb_core/src/workflow/concurrent/lane_end.rs"]
mod lane_end {
fn check_routing(end: &CompiledNode, join: StepIdx) -> Result<(), WorkflowError> {
    if end
        .routing
        .next
        .step()
        .is_some_and(|step| super::scope_policy::belongs(step.get(), join.get()))
    {
        Ok(())
    } else {
        Err(WorkflowError::LoopRegionUnpaired { control: end.id })
    }
}
}
