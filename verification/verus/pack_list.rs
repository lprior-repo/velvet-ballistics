#[path = "../../crates/vb_storage/src/pack_list.rs"]
mod pack_list;
use vstd::prelude::*;
verus! {
/// Local comparisons are enough to rule out two eligible packs for one
/// action anywhere in the table, including non-adjacent duplicates.
fn unique(actions: Vec<u16>, maximum: usize, expected: usize, policy: bool, digest: bool) -> (ok: bool)
    ensures ok ==> policy && digest && 0 < actions@.len() <= maximum && actions@.len() == expected,
        ok ==> forall|a: int,b: int| 0 <= a < b < actions@.len() ==> actions@[a] < actions@[b],
        policy && digest && 0 < actions@.len() <= maximum && actions@.len() == expected
            && (forall|a: int,b: int| 0 <= a < b < actions@.len() ==> actions@[a] < actions@[b]) ==> ok,
{
    if !pack_list::envelope(policy,actions.len(),maximum,digest)
        || !pack_list::populated(actions.len(),maximum)
        || !pack_list::complete(actions.len(),expected) { return false; }
    let mut i = 1usize;
    while i < actions.len()
        invariant 1 <= i <= actions@.len(), policy, digest, actions@.len() <= maximum, actions@.len() == expected,
            forall|a: int,b: int| 0 <= a < b < i ==> actions@[a] < actions@[b],
        decreases actions@.len() - i,
    {
        if !pack_list::ordered(actions[i-1], actions[i]) { return false; }
        assert forall|a: int| 0 <= a < i implies actions@[a] < actions@[i as int] by {
            if a < i-1 { assert(actions@[a] < actions@[i-1]); }
        }
        i += 1;
    }
    true
}
}
