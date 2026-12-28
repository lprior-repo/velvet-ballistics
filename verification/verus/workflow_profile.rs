#[path = "../../crates/vb_core/src/workflow/profile_policy.rs"]
mod profile_policy;
use vstd::prelude::*;

verus! {
pub fn profile_scan(tags: &[(bool, bool, bool)]) -> (needed: bool)
    ensures needed == (exists|k: int| 0 <= k < tags.len() &&
        (tags@[k].0 || tags@[k].1 || tags@[k].2)),
{
    let mut i = 0usize;
    while i < tags.len()
        invariant i <= tags.len(),
            forall|k: int| 0 <= k < i ==> !(tags@[k].0 || tags@[k].1 || tags@[k].2),
        decreases tags.len() - i,
    {
        let (start, end, join) = tags[i];
        if profile_policy::needs_analysis(profile_policy::detect(start, end, join)) {
            assert(tags@[i as int].0 || tags@[i as int].1 || tags@[i as int].2);
            return true;
        }
        i += 1;
    }
    false
}
} // verus!
