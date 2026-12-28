#[path = "../../crates/vb_core/src/budget/concurrent/loop_width.rs"]
mod loop_width;

use vstd::prelude::*;

verus! {

pub fn nested(outer: u64, inner: u64, slots: u64) -> (out: (bool, u64))
    requires slots > 0,
    ensures out.0 == (outer > 0 && inner > 0), out.0 == (out.1 > 0),
        out.1 <= outer, out.1 <= inner, out.1 <= slots,
{
    let active = loop_width::active(true, outer);
    let width = loop_width::width(outer, slots);
    (loop_width::active(active, inner), loop_width::width(inner, width))
}

pub fn legacy_child(n: u64) -> (active: bool)
    ensures active,
{
    loop_width::active(true, loop_width::passes(n))
}

} // verus!
