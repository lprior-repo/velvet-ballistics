// Proof for the replay step-edge decision kernel. The production kernel is
// `crates/vb_core/src/workflow/step_edge.rs::step_edge_allowed`, included here by path so the
// verified code is the code that replay runs. The control-successor scan in
// `crates/vb_core/src/workflow/plan_successors.rs` is not proved here: it is a loop over the
// plan's node list and is checked by the TLA+ model `specs/tla/ReplayOrder.tla` and by replay tests.
use vstd::prelude::*;

verus! {

#[path = "../../crates/vb_core/src/workflow/step_edge.rs"]
mod production;

pub use production::step_edge_allowed;

pub open spec fn spec_step_edge_allowed(previous: u16, next: u16, successor_found: bool) -> bool {
    next == previous || successor_found
}

// A repeat of the same step is never a jump, whatever the plan says.
proof fn repeat_of_same_step_is_allowed(previous: u16, successor_found: bool)
    ensures
        spec_step_edge_allowed(previous, previous, successor_found),
{
}

// A different step is allowed only when the plan has a control edge to it.
proof fn different_step_needs_an_edge(previous: u16, next: u16)
    requires
        next != previous,
    ensures
        spec_step_edge_allowed(previous, next, true) == true,
        spec_step_edge_allowed(previous, next, false) == false,
{
}

// The exec kernel agrees with the spec on every input.
fn step_edge_allowed_matches_spec(previous: u16, next: u16, successor_found: bool) -> (out: bool)
    ensures
        out == spec_step_edge_allowed(previous, next, successor_found),
{
    production::step_edge_allowed(previous, next, successor_found)
}

// A backward step to a different step with no control edge is refused. A backward step that
// has an edge (a loop's back edge) is allowed by `different_step_needs_an_edge`.
proof fn backward_jump_without_edge_is_refused(previous: u16, next: u16)
    requires
        next < previous,
    ensures
        !spec_step_edge_allowed(previous, next, false),
{
}

} // verus!
