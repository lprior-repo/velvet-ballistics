#[path = "../../crates/vb_core/src/workflow/peak_policy.rs"]
mod peak_policy;
use vstd::prelude::*;

verus! {
pub fn capacity_chain(items: u32, first: u32, second: u32) -> (cap: u32)
    ensures cap <= first && cap <= second && cap <= items,
        items <= first && items <= second ==> cap == items,
{
    peak_policy::effective(peak_policy::effective(items, first), second)
}

pub fn sibling_order(initial: u16, a: u16, b: u16) -> (out: (u16, u16))
    ensures out.0 == out.1, out.0 >= a && out.0 >= b && out.0 >= initial,
{
    (peak_policy::peak(peak_policy::peak(initial, a), b),
     peak_policy::peak(peak_policy::peak(initial, b), a))
}

pub fn root_once(seen: bool) -> (valid: (bool, bool))
    ensures valid.0 != valid.1,
{
    (peak_policy::accounted(seen, false), peak_policy::accounted(seen, true))
}
} // verus!
