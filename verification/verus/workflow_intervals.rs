#[path = "../../crates/vb_core/src/workflow/loop_regions/interval.rs"]
mod interval;

use vstd::prelude::*;

verus! {

// Given an instruction in both loops, the earlier body owns every instruction
// of the later loop, not just the point at which the overlap was detected.
pub fn shared_step(a: u16, b: u16, c: u16, d: u16, shared: u16, other: u16) -> (ok: bool)
    requires a <= c,
    ensures ok ==> a < c && d < b && (c <= other <= d ==> a < other < b),
{
    interval::compatible(a, b, c, d)
        && interval::covers(a, b, shared)
        && interval::covers(c, d, shared)
}

pub fn nested_chain(a: u16, b: u16, c: u16, d: u16, e: u16, f: u16) -> (ok: bool)
    requires a < c < e <= f, e <= d, c <= b,
    ensures ok ==> a < e && f < b,
{
    interval::compatible(a, b, c, d) && interval::compatible(c, d, e, f)
}

} // verus!
