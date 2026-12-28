#[path = "../../crates/vb_storage/src/policy_owner.rs"]
mod policy_owner;
use vstd::prelude::*;
verus! {
/// A chain of policy records that keeps passing its inner owner forward
/// cannot change the run named by the first envelope, even across re-encoding.
fn forward(first: u64, nested: Vec<u64>) -> (cut: usize)
    ensures cut <= nested@.len(),
        forall|j: int| 0 <= j < cut ==> nested@[j] == first,
        cut < nested@.len() ==> nested@[cut as int] != first,
{
    let mut i = 0usize;
    let mut outer = first;
    while i < nested.len()
        invariant i <= nested@.len(), outer == first,
            forall|j: int| 0 <= j < i ==> nested@[j] == first,
        decreases nested@.len() - i,
    {
        if !policy_owner::matches_owner(outer,nested[i]) { return i; }
        outer = nested[i];
        i += 1;
    }
    i
}
}
