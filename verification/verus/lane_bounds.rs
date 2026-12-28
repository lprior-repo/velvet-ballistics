#[path = "../../crates/vb_core/src/budget/concurrent/lane_bounds.rs"]
mod lane_bounds;

use vstd::prelude::*;

verus! {

pub fn lane_path(start: usize, step: usize, join: usize, count: usize) -> (out: (bool, bool))
    requires start < step < join, count > 0,
    ensures out.0, !out.1,
{
    let valid = lane_bounds::nonempty(count) && lane_bounds::forward(start, join)
        && lane_bounds::inside(start, step, join);
    (valid && lane_bounds::ordinary(true, false, lane_bounds::stops(step, join)),
        lane_bounds::ordinary(true, false, lane_bounds::stops(join, join)))
}

pub fn finish_lane(owner: bool, routes: bool) -> (ok: bool)
    ensures ok == (owner && routes),
{
    !lane_bounds::ordinary(true, true, false) && lane_bounds::end(owner, routes)
}

} // verus!
