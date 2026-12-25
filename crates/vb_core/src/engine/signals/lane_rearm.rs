#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

use crate::frame::StepState;

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LaneRearm {
    Pending,
    Keep,
    Refuse,
}

/// Decides what a concurrent for_each lane does to one of its steps when the lane
/// wraps around: a succeeded step is re-armed, a failure that a handler recovered
/// inside the lane is re-armed, and an unhandled failure refuses the rearm.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == LaneRearm::Pending <==> (state == StepState::Succeeded || (state == StepState::Failed && handled)),
    out == LaneRearm::Refuse <==> (state == StepState::Failed && !handled),
    out == LaneRearm::Keep <==> (state != StepState::Succeeded && state != StepState::Failed),
))]
#[must_use]
pub const fn lane_rearm(state: StepState, handled: bool) -> LaneRearm {
    match state {
        StepState::Succeeded => LaneRearm::Pending,
        StepState::Failed if handled => LaneRearm::Pending,
        StepState::Failed => LaneRearm::Refuse,
        _ => LaneRearm::Keep,
    }
}
