const CALLS: [&str; 4] = ["peak_policy::effective", "peak_policy::peak", "peak_policy::accounted", "peak_policy::accumulate"];

#[path = "crates/vb_core/src/workflow/concurrent/analyze.rs"]
mod analyze {
fn foreach_capacity(limit: u32, cap: u16) -> Result<u16, WorkflowError> {
    let value = super::peak_policy::effective(limit, u32::from(cap));
    u16::try_from(value).map_err(|_| WorkflowError::ResourceContractExceeded {
        resource: ContractResource::Fanout,
    })
}
}

#[path = "crates/vb_core/src/workflow/concurrent/group_frame_bound.rs"]
mod group_frame_bound {
fn foreach_peak(
    owner: StepIdx,
    limit: FanoutLimit,
    at_once: BranchCount,
    peaks: &[u16],
    max: u16,
) -> Result<u16, FrameBoundError> {
    if at_once.get() == 0 || peaks.len() != 1 {
        return Err(FrameBoundError::InvalidShape { owner });
    }
    let child = peaks
        .first()
        .copied()
        .ok_or(FrameBoundError::InvalidShape { owner })?;
    if child == 0 {
        return Err(FrameBoundError::InvalidShape { owner });
    }
    check_fanout(owner, u64::from(at_once.get()), max)?;
    let effective = u64::from(super::peak_policy::effective(
        limit.get(),
        u32::from(at_once.get()),
    ));
    let product = effective
        .checked_mul(u64::from(child))
        .ok_or(overflow(owner))?;
    let total = super::peak_policy::accumulate(product, 1).ok_or(overflow(owner))?;
    finish(owner, total)
}
fn branches_peak(
    owner: StepIdx,
    branches: &[StepIdx],
    peaks: &[u16],
    max: u16,
) -> Result<u16, FrameBoundError> {
    if branches.is_empty() || branches.len() != peaks.len() {
        return Err(FrameBoundError::InvalidShape { owner });
    }
    if peaks.contains(&0) {
        return Err(FrameBoundError::InvalidShape { owner });
    }
    let count = u64::try_from(branches.len()).map_err(|_| FrameBoundError::CountOverflow {
        owner,
        actual: u64::MAX,
    })?;
    check_fanout(owner, count, max)?;
    let total = peaks.iter().try_fold(1u64, |acc, p| {
        super::peak_policy::accumulate(acc, u64::from(*p)).ok_or(overflow(owner))
    })?;
    finish(owner, total)
}
}

#[path = "crates/vb_core/src/workflow/concurrent/peaks_layout.rs"]
mod peaks_layout {
fn validate_foreach(
    g: &ConcurrentGroupRegion,
    limit: crate::ids::FanoutLimit,
    at_once: crate::ids::BranchCount,
    body: StepIdx,
) -> Result<(), PeakError> {
    if g.mode != GroupMode::ForEachOrdered {
        return Err(PeakError::InvalidLayout);
    }
    if at_once.get() == 0 {
        return Err(PeakError::InvalidLayout);
    }
    if g.lanes.len() != 1 {
        return Err(PeakError::InvalidLayout);
    }
    let first = g.lanes.first().ok_or(PeakError::InvalidLayout)?;
    if first.entry != body {
        return Err(PeakError::InvalidLayout);
    }
    let cap = super::super::peak_policy::effective(limit.get(), u32::from(at_once.get()));
    let capacity = u16::try_from(cap).map_err(|_| PeakError::InvalidLayout)?;
    if g.capacity != capacity {
        return Err(PeakError::InvalidLayout);
    }
    Ok(())
}
}

#[path = "crates/vb_core/src/workflow/concurrent/peaks.rs"]
mod peaks {
fn lane_peak(
    current_owner: StepIdx,
    lane: &ConcurrentLaneRegion,
    registry: &[Option<&ConcurrentGroupRegion>],
    peaks: &mut [Option<PeakRequirements>],
    seen: &mut [bool],
) -> Result<PeakRequirements, PeakError> {
    let mut result = PeakRequirements {
        frames: 1,
        groups: 0,
    };
    for child_owner in lane.children.iter() {
        let child_req = child_peak(current_owner, *child_owner, registry, peaks, seen)?;
        result.frames = super::peak_policy::peak(result.frames, child_req.frames);
        result.groups = super::peak_policy::peak(result.groups, child_req.groups);
    }
    Ok(result)
}
fn roots(
    regions: &[ConcurrentGroupRegion],
    peaks: &[Option<PeakRequirements>],
    seen: &[bool],
) -> Result<PeakRequirements, PeakError> {
    let mut result = PeakRequirements {
        frames: 1,
        groups: 0,
    };
    for region in regions {
        if let Some(req) = root_peak(region, peaks, seen)? {
            result.frames = super::peak_policy::peak(result.frames, req.frames);
            result.groups = super::peak_policy::peak(result.groups, req.groups);
        }
    }
    Ok(result)
}
fn root_peak(
    region: &ConcurrentGroupRegion,
    peaks: &[Option<PeakRequirements>],
    seen: &[bool],
) -> Result<Option<PeakRequirements>, PeakError> {
    let owner = region.owner;
    let idx = owner.as_usize();
    let s = seen.get(idx).ok_or(PeakError::InvalidLayout)?;
    let expected_seen = region.parent.is_some();
    if !super::peak_policy::accounted(*s, expected_seen) {
        return Err(PeakError::InvalidLayout);
    }
    let peak = peaks
        .get(idx)
        .and_then(|v| *v)
        .ok_or(PeakError::InvalidLayout)?;
    if region.parent.is_none() {
        Ok(Some(peak))
    } else {
        Ok(None)
    }
}
fn group_count(
    region: &ConcurrentGroupRegion,
    lane_peaks: &[PeakRequirements],
) -> Result<u16, PeakError> {
    let owner = region.owner;
    let payload = match region.mode {
        GroupMode::ForEachOrdered => {
            let first = lane_peaks.first().ok_or(PeakError::InvalidLayout)?;
            let cap = u64::from(region.capacity);
            let g = u64::from(first.groups);
            cap.checked_mul(g).ok_or(overflow(owner))
        }
        GroupMode::TogetherOrdered | GroupMode::FirstSuccess => {
            lane_peaks.iter().try_fold(0u64, |acc, p| {
                super::peak_policy::accumulate(acc, u64::from(p.groups)).ok_or(overflow(owner))
            })
        }
    }?;
    let total = super::peak_policy::accumulate(payload, 1).ok_or(overflow(owner))?;
    u16::try_from(total).map_err(|_| PeakError::GroupOverflow {
        owner,
        actual: total,
    })
}
}
