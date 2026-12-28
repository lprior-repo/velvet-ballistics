#[path = "../../crates/vb_core/src/root_bundle/graph/visit_policy.rs"]
mod visit_policy;
use visit_policy::Child;
use vstd::prelude::*;

verus! {
// The caller supplies the DFS colors. This checks routing, not graph traversal.
pub(crate) fn revisit(finished: bool) -> (out: (Child, Child))
    ensures matches!(out.0, Child::Descend),
        finished ==> matches!(out.1, Child::Reuse),
        !finished ==> matches!(out.1, Child::RejectCycle),
{
    let first = visit_policy::classify(false, false);
    let active = matches!(first, Child::Descend) && !finished;
    (first, visit_policy::classify(finished, active))
}
} // verus!
