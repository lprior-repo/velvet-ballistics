#[path = "../../crates/vb_core/src/budget/lifetime_kernel.rs"]
mod lifetime_kernel;

use lifetime_kernel::Deadline;
use vstd::prelude::*;

verus! {

/// A run looked at again and again, as time goes on and as the process
/// restarts. It is over from the first moment past its limit and stays over,
/// and it is never ended a moment too early.
fn first_overdue(started: u64, seconds: u64, looks: &[u64]) -> (out: usize)
    requires
        started + seconds * 1_000 <= u64::MAX,
        forall|i: int, j: int| 0 <= i <= j < looks@.len() ==> looks@[i] <= looks@[j],
    ensures
        out <= looks@.len(),
        forall|i: int| 0 <= i < out ==> #[trigger] looks@[i] <= started + seconds * 1_000,
        forall|i: int| out <= i < looks@.len() ==> #[trigger] looks@[i] > started + seconds * 1_000,
{
    let mut i: usize = 0;
    while i < looks.len()
        invariant
            i <= looks@.len(), started + seconds * 1_000 <= u64::MAX,
            forall|i: int, j: int| 0 <= i <= j < looks@.len() ==> looks@[i] <= looks@[j],
            forall|k: int| 0 <= k < i ==> #[trigger] looks@[k] <= started + seconds * 1_000,
        decreases looks@.len() - i,
    {
        match lifetime_kernel::deadline(started, seconds) {
            Deadline::At { deadline, .. } => {
                if lifetime_kernel::is_over(looks[i], deadline) { return i; }
            },
            _ => { assert(false); },
        }
        i += 1;
    }
    i
}

}
