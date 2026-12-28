#[path = "../../crates/vb_storage/src/inputs/submission/submission_origin.rs"]
mod submission_origin;

use vstd::prelude::*;

verus! {

/// Retrying a submission at arbitrary clock readings (even after a clock
/// rollback) succeeds at the first eligible reading, never before.
fn first_eligible(origin: u64, readings: &[u64]) -> (cut: usize)
    ensures
        cut <= readings@.len(),
        forall|k: int| 0 <= k < cut ==> readings@[k] < origin,
        cut < readings@.len() ==> readings@[cut as int] >= origin,
{
    let mut i = 0usize;
    while i < readings.len()
        invariant
            i <= readings@.len(),
            forall|k: int| 0 <= k < i ==> readings@[k] < origin,
        decreases readings@.len() - i,
    {
        if submission_origin::has_started(origin, readings[i]) {
            return i;
        }
        i += 1;
    }
    i
}

}
