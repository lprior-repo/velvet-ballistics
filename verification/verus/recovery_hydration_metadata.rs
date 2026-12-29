#[path = "../../crates/vb_storage/src/recovery/hydrate/preconditions/metadata_rules.rs"]
mod metadata_rules;

use vstd::prelude::*;

verus! {

/// Projection of just the four metadata guards, not the gap check or hydration.
fn accepts_metadata(requested: u64, owner: u64, cut: u64, tail: &[(u64, u64)],
                    slots_empty: bool, taint_empty: bool) -> (ok: bool)
    ensures ok == (owner == requested
        && (tail@.len() > 0 || !slots_empty || !taint_empty)
        && forall|i: int| 0 <= i < tail@.len() ==>
            (#[trigger] tail@[i]).0 == requested && tail@[i].1 > cut),
{
    if !metadata_rules::same_run(owner, requested) {
        return false;
    }
    let mut i: usize = 0;
    while i < tail.len()
        invariant
            i <= tail@.len(),
            forall|k: int| 0 <= k < i ==>
                (#[trigger] tail@[k]).0 == requested && tail@[k].1 > cut,
        decreases tail@.len() - i,
    {
        let (run, seq) = tail[i];
        if !metadata_rules::same_run(run, requested) || !metadata_rules::after_snapshot(seq, cut) {
            assert(!(tail@[i as int].0 == requested && tail@[i as int].1 > cut));
            return false;
        }
        i += 1;
    }
    metadata_rules::has_evidence(tail.len() == 0, slots_empty, taint_empty)
}

} // verus!
