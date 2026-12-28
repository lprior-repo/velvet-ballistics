#[path = "../../crates/vb_core/src/workflow/scope_policy.rs"]
mod scope_policy;
use vstd::prelude::*;

verus! {
pub fn same_owner(seed: u16, start: u16, entry: u16, end: u16, other: u16, finish: u16) -> (ok: bool)
    ensures ok ==> seed == finish && entry == other,
{
    scope_policy::belongs(seed, start) && scope_policy::same_lane(start, entry, end, other)
        && scope_policy::belongs(end, finish)
}

pub fn join_ready(root: bool, reached: bool, correct: bool) -> (out: (bool, bool))
    ensures !out.0, out.1 == (root && reached && correct),
{
    let known = scope_policy::covered(correct, root, reached);
    (known && scope_policy::ready(true, false), known && scope_policy::ready(true, true))
}
// An unregistered two-hop path cannot return to, or precede, its start.
pub fn ordinary_path(a: u16, b: u16, c: u16) -> (ordinary: bool)
    ensures ordinary ==> a + 2 <= c && c != a,
{
    !scope_policy::needs_backedge(a, b) && !scope_policy::needs_backedge(b, c)
}

} // verus!
