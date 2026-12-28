const CALLS: [&str; 2] = ["pair_policy::plain", "pair_policy::linked"];

#[path = "crates/vb_core/src/workflow/concurrent/pair.rs"]
mod pair {
pub(super) fn validate_concurrent_pair(
    parts: &WorkflowParts,
    start: StepIdx,
) -> Result<(), WorkflowError> {
    let src = at(parts, start)?;
    if !super::pair_policy::plain(
        src.output.slot().is_some(),
        src.retry.is_some(),
        src.routing.next.step().is_some(),
    ) {
        return Err(WorkflowError::LoopRegionUnpaired { control: start });
    }
    let join = match src.kind {
        K::ForEachConcurrentStart { join, .. }
        | K::TogetherConcurrentStart { join, .. }
        | K::FirstSuccessStart { join, .. } => join,
        _ => return Err(WorkflowError::LoopRegionUnpaired { control: start }),
    };
    check_join_direction(start, join)?;
    check_output(parts, join)?;
    check_continuation(parts, start, join)
}
}

#[path = "crates/vb_core/src/workflow/concurrent/lane_end.rs"]
mod lane_end {
pub(super) fn validate(parts: &WorkflowParts, end: &CompiledNode) -> Result<(), WorkflowError> {
    let owner = match end.kind {
        K::ConcurrentLaneEnd { owner, result } => {
            if !super::pair_policy::plain(end.output.slot().is_some(), end.retry.is_some(), false) {
                return Err(WorkflowError::LoopRegionUnpaired { control: end.id });
            }
            validate_concurrent_pair(parts, owner)?;
            check_slot(parts, result)?;
            owner
        }
        _ => return Err(WorkflowError::LoopRegionUnpaired { control: end.id }),
    };
    let join = derive_join(parts, owner)?;
    check_bounds(owner, end.id, join)?;
    check_routing(end, join)?;
    check_error_routes(parts, end, owner, join)
}
}

#[path = "crates/vb_core/src/workflow/concurrent/peaks_layout.rs"]
mod peaks_layout {
fn validate_join(parts: &WorkflowParts, owner: StepIdx, join: StepIdx) -> Result<(), PeakError> {
    let join_node = parts
        .nodes
        .get(join.as_usize())
        .ok_or(PeakError::InvalidLayout)?;
    match &join_node.kind {
        K::ConcurrentGroupJoin { owner: o, .. } => {
            if !super::super::pair_policy::linked(*o == owner, join_node.id == join) {
                return Err(PeakError::InvalidLayout);
            }
        }
        _ => return Err(PeakError::InvalidLayout),
    }
    Ok(())
}
}
