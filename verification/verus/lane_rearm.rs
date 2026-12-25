mod frame_marks;
pub use frame_marks::transition as frame;

#[path = "../../crates/vb_core/src/engine/signals/lane_rearm.rs"]
mod lane_rearm;

use frame::StepState;
use lane_rearm::LaneRearm;
use vstd::prelude::*;

verus! {

pub fn rearm(state: StepState, handled: bool) -> (out: LaneRearm)
    ensures
        out == LaneRearm::Pending <==> (state == StepState::Succeeded || (state == StepState::Failed && handled)),
        out == LaneRearm::Refuse <==> (state == StepState::Failed && !handled),
        out == LaneRearm::Keep <==> (state != StepState::Succeeded && state != StepState::Failed),
{
    lane_rearm::lane_rearm(state, handled)
}
} // verus!
