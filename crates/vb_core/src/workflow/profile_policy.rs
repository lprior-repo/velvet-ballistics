#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
pub enum WorkflowIrProfile {
    LegacyV2,
    ConcurrentV3,
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == matches!(profile, WorkflowIrProfile::ConcurrentV3),
))]
pub(super) const fn needs_analysis(profile: WorkflowIrProfile) -> bool {
    !matches!(profile, WorkflowIrProfile::LegacyV2)
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    matches!(out, WorkflowIrProfile::ConcurrentV3) == (start || lane_end || join),
))]
pub(super) const fn detect(start: bool, lane_end: bool, join: bool) -> WorkflowIrProfile {
    if start || lane_end || join {
        WorkflowIrProfile::ConcurrentV3
    } else {
        WorkflowIrProfile::LegacyV2
    }
}
