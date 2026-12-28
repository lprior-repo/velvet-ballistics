use crate::ids::StepIdx;
use crate::workflow::{
    CompiledLoopRegion, CompiledNode, CompiledNodeKind, ContractResource, WorkflowError,
    WorkflowParts,
};

pub(super) type Backedges = [Option<CompiledLoopRegion>];
pub(super) type LaneWalk = (Vec<StepIdx>, Vec<StepIdx>, Option<StepIdx>);

struct Walk<'a> {
    owner: StepIdx,
    entry: StepIdx,
    bound: StepIdx,
    queue: Vec<StepIdx>,
    /// One flag for each step from `entry` to `bound`. Flags for the whole plan would make
    /// the check of a plan with many lanes quadratic.
    seen: Vec<bool>,
    ends: Vec<StepIdx>,
    children: Vec<StepIdx>,
    suspension: Option<StepIdx>,
    legacy: &'a Backedges,
}

impl Walk<'_> {
    fn place(&self, step: StepIdx) -> Option<usize> {
        step.as_usize().checked_sub(self.entry.as_usize())
    }

    fn repeats(&self, from: StepIdx, target: StepIdx) -> bool {
        super::concurrent_backedges::loop_start(self.legacy, from, target)
            .and_then(|start| self.seen.get(self.place(start)?))
            .copied()
            == Some(true)
    }
}

pub(super) fn scratch<T>(count: usize) -> Result<Vec<T>, WorkflowError> {
    let mut vec: Vec<T> = Vec::new();
    vec.try_reserve_exact(count)
        .map_err(|_| WorkflowError::ResourceContractExceeded {
            resource: ContractResource::LoopRegions,
        })?;
    Ok(vec)
}
fn init(
    owner: StepIdx,
    entry: StepIdx,
    bound: StepIdx,
    legacy: &Backedges,
) -> Result<Walk<'_>, WorkflowError> {
    let count = bound.as_usize().saturating_sub(entry.as_usize());
    let mut seen = scratch(count)?;
    seen.resize(count, false);
    let queue = scratch(count)?;
    let ends = scratch(count)?;
    let children = scratch(count)?;
    Ok(Walk {
        owner,
        entry,
        bound,
        queue,
        seen,
        ends,
        children,
        suspension: None,
        legacy,
    })
}

pub(super) fn entries(node: &CompiledNode) -> Result<(&[StepIdx], StepIdx), WorkflowError> {
    match &node.kind {
        CompiledNodeKind::ForEachConcurrentStart { body, join, .. } => {
            Ok((std::slice::from_ref(body), *join))
        }
        CompiledNodeKind::TogetherConcurrentStart { branches, join }
        | CompiledNodeKind::FirstSuccessStart { branches, join } => Ok((branches.as_ref(), *join)),
        _ => Err(WorkflowError::LoopRegionUnpaired { control: node.id }),
    }
}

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

fn record_child(
    parts: &WorkflowParts,
    w: &mut Walk<'_>,
    node: &CompiledNode,
) -> Result<(), WorkflowError> {
    super::concurrent_start_entries::validate(parts, node)?;
    let (_, join) = entries(node)?;
    if join >= w.bound {
        return Err(WorkflowError::LoopRegionCrossing {
            control: w.owner,
            from: node.id,
            to: join,
        });
    }
    w.children.push(node.id);
    Ok(())
}

fn record(
    parts: &WorkflowParts,
    w: &mut Walk<'_>,
    node: &CompiledNode,
) -> Result<bool, WorkflowError> {
    match &node.kind {
        CompiledNodeKind::ConcurrentLaneEnd { owner, .. } => {
            if *owner != w.owner {
                return Err(WorkflowError::LoopRegionUnpaired { control: node.id });
            }
            super::concurrent_lane_end::validate(parts, node)?;
            w.ends.push(node.id);
            Ok(true)
        }
        CompiledNodeKind::ForEachConcurrentStart { .. }
        | CompiledNodeKind::TogetherConcurrentStart { .. }
        | CompiledNodeKind::FirstSuccessStart { .. } => {
            record_child(parts, w, node)?;
            Ok(false)
        }
        CompiledNodeKind::Do { .. }
        | CompiledNodeKind::WaitUntil { .. }
        | CompiledNodeKind::WaitEvent { .. }
        | CompiledNodeKind::Ask { .. }
        | CompiledNodeKind::AskResume { .. } => {
            if w.suspension.is_none() {
                w.suspension = Some(node.id);
            }
            Ok(false)
        }
        _ => Ok(false),
    }
}

fn visit(
    parts: &WorkflowParts,
    w: &mut Walk<'_>,
    node: &CompiledNode,
) -> Result<(), WorkflowError> {
    let own_end = record(parts, w, node)?;
    let next = super::concurrent_targets::targets(parts, node)?;
    if !own_end && !super::concurrent_targets::has_normal_successor(node)? {
        return Err(WorkflowError::LoopRegionUnpaired { control: w.owner });
    }
    for target in next {
        enqueue(w, node.id, target)?;
    }
    Ok(())
}

fn walk_state<'a>(
    parts: &WorkflowParts,
    legacy: &'a Backedges,
    owner: StepIdx,
    entry: StepIdx,
) -> Result<Walk<'a>, WorkflowError> {
    let bound = boundary(parts, owner, entry)?;
    let mut w = init(owner, entry, bound, legacy)?;
    enqueue(&mut w, owner, entry)?;
    for index in 0..parts.nodes.len() {
        let Some(step) = w.queue.get(index).copied() else {
            break;
        };
        let node = super::concurrent_pair::at(parts, step)?;
        visit(parts, &mut w, node)?;
    }
    if w.ends.is_empty() {
        return Err(WorkflowError::LoopRegionUnpaired { control: owner });
    }
    Ok(w)
}

pub(super) fn walk_lane(
    parts: &WorkflowParts,
    legacy: &Backedges,
    owner: StepIdx,
    entry: StepIdx,
) -> Result<LaneWalk, WorkflowError> {
    let w = walk_state(parts, legacy, owner, entry)?;
    Ok((w.ends, w.children, w.suspension))
}

pub(super) fn lane_members(
    parts: &WorkflowParts,
    legacy: &Backedges,
    owner: StepIdx,
    entry: StepIdx,
) -> Result<Vec<StepIdx>, WorkflowError> {
    let w = walk_state(parts, legacy, owner, entry)?;
    Ok(w.queue)
}

pub(super) fn check_start(
    parts: &WorkflowParts,
    legacy: &Backedges,
    owner: StepIdx,
) -> Result<(), WorkflowError> {
    let src = super::concurrent_pair::at(parts, owner)?;
    let (starts, _) = entries(src)?;
    for entry in starts.iter() {
        let w = walk_state(parts, legacy, owner, *entry)?;
        if let Some(step) = w.suspension {
            return Err(WorkflowError::ConcurrentLaneSuspension {
                owner: w.owner,
                step,
            });
        }
    }
    Ok(())
}
