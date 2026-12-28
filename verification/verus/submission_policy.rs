#[path = "../../crates/vb_storage/src/submission_policy.rs"]
mod submission_policy;
use submission_policy::Requirement;
use vstd::prelude::*;
verus! {
struct Request { known: bool, relaxed: bool, live: bool, required: usize, granted: usize, direct: bool }
spec fn authorized(r: Request) -> bool {
    r.known && (r.relaxed || r.live) && (if r.direct { r.required == 0 } else { r.required == r.granted })
}
/// A catalog grant cannot carry forward to a direct submission; relaxing
/// the live-version test cannot broaden the capability decision.
fn authorize_prefix(rows: Vec<Request>) -> (cut: usize)
    ensures cut <= rows@.len(),
        forall|j: int| 0 <= j < cut ==> authorized(#[trigger] rows@[j]),
        cut < rows@.len() ==> !authorized(rows@[cut as int]),
{
    let mut i = 0usize;
    while i < rows.len()
        invariant i <= rows@.len(), forall|j: int| 0 <= j < i ==> authorized(#[trigger] rows@[j]),
        decreases rows@.len() - i,
    {
        let r = &rows[i];
        let mode = submission_policy::requirement(r.known,r.relaxed);
        if matches!(mode, Requirement::Refuse) || (matches!(mode, Requirement::CheckLive) && !r.live) { return i; }
        let grants = if r.direct { 0usize } else { r.granted };
        if !submission_policy::exact_grants(r.required, grants) { return i; }
        i += 1;
    }
    i
}
}
