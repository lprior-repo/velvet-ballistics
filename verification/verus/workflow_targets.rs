#[path = "../../crates/vb_core/src/workflow/target_policy.rs"]
mod target_policy;
use vstd::prelude::*;

verus! {
pub fn continuation(owner: usize, join: usize, next: usize, count: usize) -> (ok: bool)
    ensures ok ==> owner + 3 <= count && owner < next && join < count,
{
    target_policy::available(owner, join) && target_policy::available(join, next)
        && target_policy::available(next, count)
}

pub fn split(body: u16, done: u16, target: u16) -> (both: bool)
    ensures !both,
{
    target_policy::distinct(body, done) && !target_policy::distinct(body, target)
        && !target_policy::distinct(done, target)
}

pub fn fallback_only(branches: usize, fallback: bool) -> (out: bool)
    ensures out == (branches == 0 && fallback),
{
    target_policy::routed(branches, fallback) && !target_policy::available(0, branches)
}
} // verus!
