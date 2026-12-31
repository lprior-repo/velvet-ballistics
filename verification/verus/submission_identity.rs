// Only the Verus loop invariants use expression attributes.
#![cfg_attr(verus_keep_ghost, feature(proc_macro_hygiene))]

#[path = "../../crates/vb_ipc/src/server/handlers/submission_identity.rs"]
mod submission_identity;
use vstd::prelude::*;
verus! {
/// The first accepted resolution is exactly the earliest matching digest,
/// regardless of the number of preceding substitutions.
fn retries(requested: &[u8; 32], results: &[[u8; 32]]) -> (first: Option<usize>)
    ensures
        first is None <==> forall|j: int| 0 <= j < results.len() ==>
            (#[trigger] results@[j])@ != requested@,
        first is Some ==> first->0 < results.len() &&
            results@[first->0 as int]@ == requested@ &&
            (forall|j: int| 0 <= j < first->0 ==> (#[trigger] results@[j])@ != requested@),
{
    let mut i = 0usize;
    while i < results.len()
        invariant
            i <= results.len(),
            forall|j: int| 0 <= j < i ==> (#[trigger] results@[j])@ != requested@,
        decreases results.len() - i,
    {
        if submission_identity::matches_digest(&results[i], requested) {
            return Some(i);
        }
        i += 1;
    }
    None
}
}
