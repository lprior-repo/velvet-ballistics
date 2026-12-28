#[path = "../../crates/vb_core/src/workflow/stack_policy.rs"]
mod stack_policy;
use vstd::prelude::*;

verus! {
// Depths are supplied after the checked consumption and push for each op.
pub fn exact_peak(depths: &[u8], declared: u8) -> (ok: bool)
    ensures ok ==> forall|k: int| 0 <= k < depths.len() ==> depths@[k] <= declared,
        ok && depths.len() > 0 ==> exists|k: int| 0 <= k < depths.len() && depths@[k] == declared,
{
    let mut i = 0usize;
    let mut high = 0u8;
    while i < depths.len()
        invariant i <= depths.len(),
            i == 0 ==> high == 0,
            forall|k: int| 0 <= k < i ==> depths@[k] <= high,
            i > 0 ==> exists|k: int| 0 <= k < i && depths@[k] == high,
        decreases depths.len() - i,
    {
        let next = stack_policy::observe(high, depths[i]);
        if next == depths[i] { assert(depths@[i as int] == next); }
        high = next;
        i += 1;
    }
    stack_policy::exact(high, declared)
}
} // verus!
