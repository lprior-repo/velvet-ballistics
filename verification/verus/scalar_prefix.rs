#[path = "../../crates/vb_storage/src/recovery/complete_scalar/driver/events/prefix_barrier.rs"]
mod prefix_barrier;

use vstd::prelude::*;

verus! {

// The prefix remains open exactly while every row so far is admission metadata.
fn scan(headers: &[bool]) -> (closed: bool)
    ensures !closed == (forall|i: int| 0 <= i < headers@.len() ==> #[trigger] headers@[i]),
{
    let mut closed = false;
    let mut n = 0usize;
    while n < headers.len()
        invariant
            n <= headers@.len(),
            !closed == (forall|i: int| 0 <= i < n ==> #[trigger] headers@[i]),
        decreases headers@.len() - n,
    {
        closed = prefix_barrier::after_row(closed, headers[n]);
        n += 1;
    }
    closed
}

} // verus!
