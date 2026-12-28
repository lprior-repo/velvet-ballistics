const CALLS: [&str; 3] = ["lane_order::interior", "lane_order::tighten", "lane_order::in_lane"];

#[path = "crates/vb_core/src/workflow/concurrent/lane_end.rs"]
mod lane_end {
fn check_bounds(owner: StepIdx, end: StepIdx, join: StepIdx) -> Result<(), WorkflowError> {
    if super::lane_order::interior(owner.get(), end.get(), join.get()) {
        Ok(())
    } else {
        Err(WorkflowError::LoopRegionCrossing {
            control: owner,
            from: end,
            to: join,
        })
    }
}
fn check_error_routes(
    parts: &WorkflowParts,
    end: &CompiledNode,
    owner: StepIdx,
    join: StepIdx,
) -> Result<(), WorkflowError> {
    for target in super::concurrent_targets::targets(parts, end)? {
        if !super::lane_order::interior(owner.get(), target.get(), join.get()) {
            return Err(WorkflowError::LoopRegionCrossing {
                control: owner,
                from: end.id,
                to: target,
            });
        }
    }
    Ok(())
}
}

#[path = "crates/vb_core/src/workflow/concurrent/start_entries.rs"]
mod start_entries {
fn validate_concurrent_entries(
    parts: &WorkflowParts,
    src: &CompiledNode,
    entries: &[StepIdx],
    join: StepIdx,
) -> Result<(), WorkflowError> {
    if entries.is_empty() {
        return Err(WorkflowError::EmptyBranchTable);
    }
    if !super::compile_limits::fits_count(
        entries.len(),
        usize::from(parts.resource_contract.max_fanout),
    ) {
        return Err(WorkflowError::ResourceContractExceeded {
            resource: ContractResource::Fanout,
        });
    }
    let node_count = parts.nodes.len();
    for entry in entries {
        validate_step(*entry, node_count)?;
        if !super::lane_order::interior(src.id.get(), entry.get(), join.get()) {
            return Err(WorkflowError::LoopRegionCrossing {
                control: src.id,
                from: src.id,
                to: *entry,
            });
        }
    }
    validate_concurrent_entry_uniqueness(src, entries)
}
}

#[path = "crates/vb_core/src/workflow/concurrent/lane_walk.rs"]
mod lane_walk {
pub(super) fn boundary(
    parts: &WorkflowParts,
    owner: StepIdx,
    entry: StepIdx,
) -> Result<StepIdx, WorkflowError> {
    let node = super::concurrent_pair::at(parts, owner)?;
    let (starts, join) = entries(node)?;
    if !starts.contains(&entry) {
        return Err(WorkflowError::LoopRegionUnpaired { control: owner });
    }
    Ok(StepIdx::new(
        starts.iter().fold(join.get(), |bound, step| {
            super::lane_order::tighten(entry.get(), bound, step.get())
        }),
    ))
}
fn enqueue(w: &mut Walk<'_>, from: StepIdx, target: StepIdx) -> Result<(), WorkflowError> {
    if !super::lane_order::in_lane(w.entry.get(), target.get(), w.bound.get()) {
        return Err(WorkflowError::LoopRegionCrossing {
            control: w.owner,
            from,
            to: target,
        });
    }
    if target <= from && !w.repeats(from, target) {
        return Err(WorkflowError::LoopRegionUnsupported {
            control: w.owner,
            step: from,
        });
    }
    let flag = w
        .place(target)
        .and_then(|place| w.seen.get_mut(place))
        .ok_or(WorkflowError::StepOutOfBounds { step: target })?;
    if !*flag {
        *flag = true;
        w.queue.push(target);
    }
    Ok(())
}
}
