#[path = "../../crates/vb_core/src/budget/budget_bounds.rs"]
mod budget_bounds;

use vstd::prelude::*;

verus! {

pub fn tighten(request: u64, first: u64, second: u64) -> (ok: bool)
    requires second <= first,
    ensures ok == (0 < request <= second),
{
    budget_bounds::positive(request, first) && budget_bounds::within(request, second)
}

pub fn two_ceilings(steps: u64, transitions: u64, cap: u64) -> (ok: bool)
    ensures ok == (0 < steps <= cap && 0 < transitions <= cap),
{
    budget_bounds::positive(steps, cap) && budget_bounds::positive(transitions, cap)
}

} // verus!
