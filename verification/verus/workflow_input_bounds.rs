#[path = "../../crates/vb_core/src/workflow/input_bounds.rs"]
mod input_bounds;

use vstd::prelude::*;

verus! {

pub fn endpoints(lo: i64, hi: i64, arbitrary: i64) -> (out: (bool, bool, bool))
    ensures out.0 == !out.1, out.0 ==> !out.2,
{
    (input_bounds::empty(lo, hi),
     input_bounds::accepts(lo, hi, lo) && input_bounds::accepts(lo, hi, hi),
     input_bounds::accepts(lo, hi, arbitrary))
}

// Both bounds supplied. An omitted lower limit does not imply this property.
pub fn lengths(lo: i64, hi: i64, value: i64) -> (ok: bool)
    ensures ok ==> 0 <= value <= hi,
{
    !input_bounds::empty(lo, hi) && !input_bounds::negative(lo)
        && !input_bounds::negative(hi) && input_bounds::accepts(lo, hi, value)
}

} // verus!
