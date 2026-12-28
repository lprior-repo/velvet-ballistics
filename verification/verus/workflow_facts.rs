#[path = "../../crates/vb_core/src/workflow/slot_flow/fact_policy.rs"]
mod fact_policy;

use vstd::prelude::*;

verus! {

// Passing a typed read after joining paths is equivalent to passing on both.
pub fn merged_read(a: u16, b: u16, missing_a: bool, missing_b: bool, allowed: u16, dynamic: u16) -> (out: (bool, bool))
    ensures out.0 == out.1,
{
    let both = fact_policy::readable(true, missing_a) && fact_policy::readable(true, missing_b)
        && fact_policy::compatible_kinds(true, a, allowed, dynamic)
        && fact_policy::compatible_kinds(true, b, allowed, dynamic);
    let merged = fact_policy::readable(true, missing_a || missing_b)
        && fact_policy::compatible_kinds(true, a | b, allowed, dynamic);
    assert((((a | b) & !allowed & !dynamic) == 0) ==
        ((a & !allowed & !dynamic) == 0 && (b & !allowed & !dynamic) == 0)) by(bit_vector);
    (both, merged)
}

pub fn constant_chain(a: u16, b: u16, c: u16) -> (ok: bool)
    requires a != 0,
    ensures ok ==> a == c,
{
    !fact_policy::conflicts(a, b) && !fact_policy::conflicts(b, c)
}

} // verus!
