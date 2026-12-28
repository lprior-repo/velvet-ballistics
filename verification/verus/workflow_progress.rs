// Ordinary edges only. Repeat backedges go through a separate validator.
#[path = "../../crates/vb_core/src/workflow/forward_edges/progress.rs"]
mod progress;

use vstd::prelude::*;

verus! {

// A path accepted edge by edge cannot cycle or take more steps than its span.
pub fn accepts_path(start: usize, targets: &[usize]) -> (ok: bool)
    ensures ok && targets.len() > 0 ==>
        start + targets.len() <= targets@[targets.len() - 1],
{
    let mut at = start;
    let mut i = 0usize;
    while i < targets.len()
        invariant
            i <= targets.len(),
            start + i <= at,
            i > 0 ==> at == targets@[i - 1],
        decreases targets.len() - i,
    {
        let next = targets[i];
        if !progress::advances(at, next) {
            return false;
        }
        at = next;
        i += 1;
    }
    true
}

} // verus!
