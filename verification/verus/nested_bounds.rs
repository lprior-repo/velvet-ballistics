#[path = "../../crates/vb_core/src/engine/validate/nested_bounds.rs"]
mod nested_bounds;
use vstd::prelude::*;
verus! {

// Search order comes from the actual traversal, not a numeric ordering. The
// sequence contains first visits after duplicate and conversion checks.
spec fn foreign(v: (u16,bool), owner: u16, join: usize, count: usize) -> bool {
    v.1 && v.0 != owner && v.0 != join && v.0 < count
}
fn first(visits: &Vec<(u16,bool)>, owner: u16, join: usize, count: usize) -> (i: usize)
    ensures i <= visits@.len(),
        forall|k: int| 0 <= k < i ==> !foreign(#[trigger] visits@[k], owner, join, count),
        i < visits@.len() ==> foreign(visits@[i as int], owner, join, count),
{
    let mut i = 0usize;
    while i < visits.len()
        invariant i <= visits@.len(),
            forall|k: int| 0 <= k < i ==> !foreign(#[trigger] visits@[k], owner, join, count),
        decreases visits.len() - i,
    {
        let (step, start) = visits[i];
        if nested_bounds::eligible(step as usize, join, count) && nested_bounds::inner(step, owner, start) { return i; }
        i += 1;
    }
    i
}

}
