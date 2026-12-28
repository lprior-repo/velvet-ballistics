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

// Search the body IDs of the wrappers in encounter order. A matching
// wrapper without a slot still shadows every later wrapper.
pub fn first_wrapper(bodies: &[u16], node: u16) -> (pos: usize)
    ensures pos <= bodies.len(),
        pos < bodies.len() ==> bodies@[pos as int] == node,
        forall|j: int| 0 <= j < pos ==> bodies@[j] != node,
{
    let mut i = 0usize;
    while i < bodies.len()
        invariant i <= bodies.len(), forall|j: int| 0 <= j < i ==> bodies@[j] != node,
        decreases bodies.len() - i,
    {
        if scope_policy::belongs(bodies[i], node) { return i; }
        i += 1;
    }
    i
}

} // verus!
