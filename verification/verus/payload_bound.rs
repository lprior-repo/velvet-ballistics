#[path = "../../crates/vb_storage/src/payload_bound.rs"]
mod payload_bound;
use vstd::prelude::*;
verus! {
/// Every prefix writable at the smaller limit remains readable at the larger one.
fn readable_prefix(sizes: Vec<u32>, write: u32, read: u32) -> (cut: usize)
    requires write <= read,
    ensures cut <= sizes@.len(),
        forall|j: int| 0 <= j < cut ==> sizes@[j] <= write && sizes@[j] <= read,
        cut < sizes@.len() ==> sizes@[cut as int] > write,
{
    let mut i = 0usize;
    while i < sizes.len()
        invariant i <= sizes@.len(), write <= read,
            forall|j: int| 0 <= j < i ==> sizes@[j] <= write && sizes@[j] <= read,
        decreases sizes@.len() - i,
    {
        if !payload_bound::fits_payload(sizes[i], write) { return i; }
        let readable = payload_bound::fits_payload(sizes[i], read);
        assert(readable);
        i += 1;
    }
    i
}
}
