#[path = "../../crates/vb_http/src/transport/origin_policy.rs"]
mod origin_policy;

use vstd::prelude::*;
verus! {

/// Even across a chain of retries, a permitted prefix never drifts from
/// the original authority or scheme. Integers identify equality classes.
fn retries(chain: &[(u64, u64)], authority: u64, scheme: u64) -> (all: bool)
    ensures all == (forall|j: int| 0 <= j < chain.len() ==>
        #[trigger] chain@[j] == (authority, scheme)),
{
    let mut i = 0usize;
    while i < chain.len()
        invariant
            i <= chain.len(),
            forall|j: int| 0 <= j < i ==> #[trigger] chain@[j] == (authority, scheme),
        decreases chain.len() - i,
    {
        let (a, s) = chain[i];
        if !origin_policy::permits(a == authority, s == scheme) {
            assert(chain@[i as int] != (authority, scheme));
            return false;
        }
        i += 1;
    }
    true
}
}
