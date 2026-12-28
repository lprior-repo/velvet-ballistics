use super::ConcurrentAnalysisError;
use super::concurrent_group_frame_bound::FrameBoundError;
use super::concurrent_lane_walk::Backedges;
use super::concurrent_ownership::{LaneOwner, is_start};
use super::concurrent_peaks::{PeakError, PeakRequirements};
use super::concurrent_regions::{ConcurrentGroupRegion, ConcurrentLaneRegion};
use crate::execution_lanes::GroupMode;
use crate::ids::StepIdx;
use crate::workflow::{
    CompiledNode, CompiledNodeKind as K, ContractResource, WorkflowError, WorkflowParts,
};

type RegionAnalysis = (Box<[ConcurrentGroupRegion]>, Option<(StepIdx, StepIdx)>);

fn foreach_capacity(limit: u32, cap: u16) -> Result<u16, WorkflowError> {
    let value = super::peak_policy::effective(limit, u32::from(cap));
    u16::try_from(value).map_err(|_| WorkflowError::ResourceContractExceeded {
        resource: ContractResource::Fanout,
    })
}

fn fixed_capacity(count: usize) -> Result<u16, WorkflowError> {
    u16::try_from(count).map_err(|_| WorkflowError::ResourceContractExceeded {
        resource: ContractResource::Fanout,
    })
}

fn mode_cap(kind: &K, owner: StepIdx) -> Result<(GroupMode, u16), WorkflowError> {
    match kind {
        K::ForEachConcurrentStart { limit, at_once, .. } => Ok((
            GroupMode::ForEachOrdered,
            foreach_capacity(limit.get(), at_once.get())?,
        )),
        K::TogetherConcurrentStart { branches, .. } => {
            Ok((GroupMode::TogetherOrdered, fixed_capacity(branches.len())?))
        }
        K::FirstSuccessStart { branches, .. } => {
            Ok((GroupMode::FirstSuccess, fixed_capacity(branches.len())?))
        }
        _ => Err(WorkflowError::LoopRegionUnpaired { control: owner }),
    }
}

fn lane(
    parts: &WorkflowParts,
    legacy: &Backedges,
    owner: StepIdx,
    entry: StepIdx,
) -> Result<(ConcurrentLaneRegion, Option<StepIdx>), WorkflowError> {
    let exclusive_end = super::concurrent_lane_walk::boundary(parts, owner, entry)?;
    let (ends, children, suspension) =
        super::concurrent_lane_walk::walk_lane(parts, legacy, owner, entry)?;
    Ok((
        ConcurrentLaneRegion {
            entry,
            exclusive_end,
            ends: ends.into_boxed_slice(),
            children: children.into_boxed_slice(),
        },
        suspension,
    ))
}

fn group(
    parts: &WorkflowParts,
    legacy: &Backedges,
    map: &[LaneOwner],
    node: &CompiledNode,
) -> Result<(ConcurrentGroupRegion, Option<StepIdx>), WorkflowError> {
    let (starts, join) = super::concurrent_lane_walk::entries(node)?;
    let mut lanes = super::concurrent_lane_walk::scratch(starts.len())?;
    let mut first_suspension = None;
    for entry in starts {
        let (lane_region, suspension) = lane(parts, legacy, node.id, *entry)?;
        if first_suspension.is_none() {
            first_suspension = suspension;
        }
        lanes.push(lane_region);
    }
    let (mode, capacity) = mode_cap(&node.kind, node.id)?;
    let parent = map
        .get(node.id.as_usize())
        .copied()
        .ok_or(WorkflowError::StepOutOfBounds { step: node.id })?
        .map(|(parent, _)| parent);
    Ok((
        ConcurrentGroupRegion {
            owner: node.id,
            join,
            parent,
            mode,
            capacity,
            lanes: lanes.into_boxed_slice(),
        },
        first_suspension,
    ))
}

fn build_regions(
    parts: &WorkflowParts,
    legacy: &Backedges,
) -> Result<RegionAnalysis, WorkflowError> {
    let map = super::concurrent_ownership::owners_with(parts, legacy)?;
    let mut groups = super::concurrent_lane_walk::scratch(parts.nodes.len())?;
    let mut first_suspension = None;
    for node in parts.nodes.iter() {
        if is_start(&node.kind) {
            let (group_region, suspension) = group(parts, legacy, &map, node)?;
            if first_suspension.is_none()
                && let Some(step) = suspension
            {
                first_suspension = Some((group_region.owner, step));
            }
            groups.push(group_region);
        }
    }
    Ok((groups.into_boxed_slice(), first_suspension))
}

pub(super) fn analyze(
    parts: &WorkflowParts,
) -> Result<Box<[ConcurrentGroupRegion]>, WorkflowError> {
    analyze_with(parts, &super::concurrent_ownership::backedges(parts)?)
}

fn analyze_with(
    parts: &WorkflowParts,
    legacy: &Backedges,
) -> Result<Box<[ConcurrentGroupRegion]>, WorkflowError> {
    let (groups, first_suspension) = build_regions(parts, legacy)?;
    if let Some((owner, step)) = first_suspension {
        return Err(WorkflowError::ConcurrentLaneSuspension { owner, step });
    }
    Ok(groups)
}

/// The groups of a whole plan, checked at its first start: the answer depends on the
/// plan alone, so a later start has nothing to add.
pub(super) fn check_groups(parts: &WorkflowParts, first: StepIdx) -> Result<(), WorkflowError> {
    let legacy = super::concurrent_backedges::validated(parts)?;
    super::concurrent_lane_walk::check_start(parts, &legacy, first)?;
    analyze_with(parts, &legacy).map(drop)
}

pub(super) fn analyze_raw(
    parts: &WorkflowParts,
) -> Result<Box<[ConcurrentGroupRegion]>, WorkflowError> {
    let (groups, _suspensions) =
        build_regions(parts, &super::concurrent_ownership::backedges(parts)?)?;
    Ok(groups)
}

fn from_frame(error: FrameBoundError) -> WorkflowError {
    match error {
        FrameBoundError::InvalidShape { owner } => {
            ConcurrentAnalysisError::InvalidShape { owner }.into()
        }
        FrameBoundError::OverFanout { owner, actual, max } => {
            ConcurrentAnalysisError::OverFanout { owner, actual, max }.into()
        }
        FrameBoundError::CountOverflow { owner, actual } => {
            ConcurrentAnalysisError::FrameOverflow { owner, actual }.into()
        }
    }
}

fn from_peak(error: PeakError) -> WorkflowError {
    match error {
        PeakError::Allocate => WorkflowError::ResourceContractExceeded {
            resource: ContractResource::LoopRegions,
        },
        PeakError::InvalidLayout => ConcurrentAnalysisError::InvalidLayout.into(),
        PeakError::Frame(error) => from_frame(error),
        PeakError::GroupOverflow { owner, actual } => {
            ConcurrentAnalysisError::GroupOverflow { owner, actual }.into()
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct ConcurrentValidation {
    pub(super) regions: Box<[ConcurrentGroupRegion]>,
    pub(super) requirements: PeakRequirements,
}

pub(super) fn validate_after_common(
    parts: &WorkflowParts,
) -> Result<ConcurrentValidation, WorkflowError> {
    let regions = analyze(parts)?;
    let requirements = super::concurrent_peaks::analyze(parts, &regions).map_err(from_peak)?;
    Ok(ConcurrentValidation {
        regions,
        requirements,
    })
}

#[test]
fn fixed_fanout_round_trips_exactly() -> Result<(), Box<dyn std::error::Error>> {
    for count in (0..=65_536usize).chain([usize::MAX]) {
        let expected = (count <= 65_535).then_some(count);
        check_assert_eq!(fixed_capacity(count).ok().map(usize::from), expected);
    }
    Ok(())
}
