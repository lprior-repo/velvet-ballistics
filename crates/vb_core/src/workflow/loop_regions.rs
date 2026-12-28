#![forbid(unsafe_code)]

use super::{WorkflowError, WorkflowParts};
use crate::ids::StepIdx;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CompiledLoopRegion {
    start: StepIdx,
    body: StepIdx,
    control: StepIdx,
    done: StepIdx,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LoopRegionSlot {
    Empty,
    Region(CompiledLoopRegion),
    NestedEntry,
    RegionAndNested(CompiledLoopRegion),
}

impl LoopRegionSlot {
    #[must_use]
    pub const fn region(&self) -> Option<&CompiledLoopRegion> {
        match self {
            Self::Empty | Self::NestedEntry => None,
            Self::Region(region) | Self::RegionAndNested(region) => Some(region),
        }
    }

    #[must_use]
    pub const fn is_nested_entry(&self) -> bool {
        match self {
            Self::Empty | Self::Region(_) => false,
            Self::NestedEntry | Self::RegionAndNested(_) => true,
        }
    }
}

impl CompiledLoopRegion {
    #[must_use]
    pub const fn start(&self) -> StepIdx {
        self.start
    }

    #[must_use]
    pub const fn body(&self) -> StepIdx {
        self.body
    }

    #[must_use]
    pub const fn control(&self) -> StepIdx {
        self.control
    }

    #[must_use]
    pub const fn done(&self) -> StepIdx {
        self.done
    }

    fn contains(self, step: StepIdx) -> bool {
        interval::covers(self.body.get(), self.control.get(), step.get())
    }
}

mod edges;
mod interval;
mod nested_entries;
mod pairing;
pub(crate) mod shapes;

pub(super) fn validate(
    parts: &WorkflowParts,
) -> Result<Box<[Option<CompiledLoopRegion>]>, WorkflowError> {
    let mut regions = empty_regions(parts.nodes.len())?;
    for node in &parts.nodes {
        pairing::cache_control(parts, node, &mut regions)?;
    }
    pairing::validate_region_relations(&regions)?;
    let mut targets = Vec::new();
    for region in regions.iter().flatten().copied() {
        edges::validate_region_edges(parts, region, &regions, &mut targets)?;
    }
    Ok(regions.into_boxed_slice())
}

pub(super) fn nested_activation_map(
    parts: &WorkflowParts,
    regions: &[Option<CompiledLoopRegion>],
) -> Result<Box<[bool]>, WorkflowError> {
    nested_entries::derive(parts, regions)
}

pub(super) fn merge_slots(
    regions: &[Option<CompiledLoopRegion>],
    nested: &[bool],
) -> Box<[LoopRegionSlot]> {
    regions
        .iter()
        .zip(nested.iter())
        .map(|(region, blocked)| match (region, *blocked) {
            (Some(region), true) => LoopRegionSlot::RegionAndNested(*region),
            (Some(region), false) => LoopRegionSlot::Region(*region),
            (None, true) => LoopRegionSlot::NestedEntry,
            (None, false) => LoopRegionSlot::Empty,
        })
        .collect()
}

fn empty_regions(count: usize) -> Result<Vec<Option<CompiledLoopRegion>>, WorkflowError> {
    let mut regions = Vec::new();
    regions
        .try_reserve_exact(count)
        .map_err(|_| resource_error())?;
    regions.resize(count, None);
    Ok(regions)
}

fn resource_error() -> WorkflowError {
    WorkflowError::ResourceContractExceeded {
        resource: crate::workflow::ContractResource::LoopRegions,
    }
}

fn crossing(region: CompiledLoopRegion, from: StepIdx, to: StepIdx) -> WorkflowError {
    WorkflowError::LoopRegionCrossing {
        control: region.control,
        from,
        to,
    }
}
