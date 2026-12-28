#[path = "../../crates/vb_storage/src/receipt_guard.rs"]
mod receipt_guard;
use vstd::prelude::*;
verus! {
struct Receipt { size: usize, input: bool, digest: bool, ordinal: u64, complete: bool, equal: bool }

spec fn sound(r: Receipt, limit: usize) -> bool {
    r.size <= limit && r.input && r.digest && r.ordinal > 0 && r.complete && r.equal
}

/// Count an arbitrary prefix of new receipts which can also pass lookup.
/// A refused write consumes no capacity. This does not model database I/O.
fn replayable(rows: Vec<Receipt>, cap: u32, limit: usize) -> (count: u32)
    ensures count <= cap, count <= rows@.len(),
        forall|j: int| 0 <= j < count ==> sound(#[trigger] rows@[j], limit),
        count < cap && count < rows@.len() ==> !sound(rows@[count as int], limit),
{
    let mut count = 0u32;
    while (count as usize) < rows.len()
        invariant count <= cap, count <= rows@.len(),
            forall|j: int| 0 <= j < count ==> sound(#[trigger] rows@[j], limit),
        decreases rows@.len() - count,
    {
        let r = &rows[count as usize];
        if !receipt_guard::room(count, cap) || !receipt_guard::bounded(r.size, limit)
            || !receipt_guard::intact(r.input, r.digest, r.ordinal)
            || !receipt_guard::reusable(r.complete, r.equal) { return count; }
        count += 1;
    }
    count
}
}
