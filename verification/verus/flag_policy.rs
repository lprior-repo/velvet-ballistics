#[path = "../../crates/vb_ipc/src/flag_policy.rs"]
mod flag_policy;

use vstd::prelude::*;
use flag_policy::Verdict;

verus! {

/// A stream may change command masks at every frame. No later valid frame
/// can hide an earlier violation, even when reserved and allowed overlap.
fn accepted_prefix(frames: &[(u16, u16)], reserved: u16) -> (n: usize)
    ensures
        n <= frames.len(),
        forall|j: int| 0 <= j < n ==> (#[trigger] frames@[j].0 & reserved) == 0
            && (frames@[j].0 & !frames@[j].1) == 0,
        n < frames.len() ==> (frames@[n as int].0 & reserved) != 0
            || (frames@[n as int].0 & !frames@[n as int].1) != 0,
{
    let mut i = 0usize;
    while i < frames.len()
        invariant
            i <= frames.len(),
            forall|j: int| 0 <= j < i ==> (#[trigger] frames@[j].0 & reserved) == 0
                && (frames@[j].0 & !frames@[j].1) == 0,
        decreases frames.len() - i,
    {
        let (raw, allowed) = frames[i];
        match flag_policy::classify(raw, reserved, allowed) {
            Verdict::Valid => i += 1,
            _ => return i,
        }
    }
    i
}
}
