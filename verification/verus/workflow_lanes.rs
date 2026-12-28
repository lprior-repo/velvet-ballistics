#[path = "../../crates/vb_core/src/workflow/lane_order.rs"]
mod lane_order;

use vstd::prelude::*;

verus! {

pub fn sibling_scan(owner: u16, entry: u16, join: u16, siblings: &[u16], target: u16) -> (ok: bool)
    ensures ok ==> owner < target < join,
        ok ==> forall|k: int| 0 <= k < siblings.len() && entry < siblings@[k] ==> target < siblings@[k],
        owner < entry < join && target == entry ==> ok,
{
    if !lane_order::interior(owner, entry, join) { return false; }
    let mut i = 0usize;
    let mut bound = join;
    while i < siblings.len()
        invariant i <= siblings.len(), entry < bound <= join,
            forall|k: int| 0 <= k < i && entry < siblings@[k] ==> bound <= siblings@[k],
        decreases siblings.len() - i,
    {
        bound = lane_order::tighten(entry, bound, siblings[i]);
        i += 1;
    }
    lane_order::in_lane(entry, target, bound)
}

pub fn order_independent(entry: u16, join: u16, a: u16, b: u16) -> (out: (u16, u16))
    ensures out.0 == out.1,
{
    (lane_order::tighten(entry, lane_order::tighten(entry, join, a), b),
     lane_order::tighten(entry, lane_order::tighten(entry, join, b), a))
}

} // verus!
