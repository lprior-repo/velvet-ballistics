#[path = "../../crates/vb_core/src/workflow/compile_limits.rs"]
mod compile_limits;

use vstd::prelude::*;

verus! {

// Checking each actual against the declaration suffices, even when the
// installation ceiling is checked only once before iterating over nodes.
pub fn contract_chain(actual: usize, declared: usize, hard: usize) -> (ok: bool)
    ensures ok ==> actual <= hard,
        actual == hard && ok ==> declared == actual,
{
    compile_limits::fits_count(declared, hard) && compile_limits::fits_count(actual, declared)
}

pub fn budget_chain(used: u64, declared: u64, hard: u64) -> (ok: bool)
    ensures ok ==> used <= hard && hard > 0,
        ok && hard == 1 ==> declared == 1,
{
    compile_limits::positive(declared) && compile_limits::fits_amount(declared, hard)
        && compile_limits::fits_amount(used, declared)
}

} // verus!
