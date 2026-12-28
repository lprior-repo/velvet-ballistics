#[path = "../../crates/vb_storage/src/journal/append_place.rs"]
mod append_place;

use vstd::prelude::*;

verus! {

/// A run that holds the rows `0..held`. A row goes in only where the history ends, so the
/// rows stay without a hole, and never more of them than one start reads.
fn append(held: u64, seq: u64, limit: u64) -> (out: Option<u64>)
    requires held <= limit, limit > 0, seq >= held,
    ensures
        out matches Some(after) ==> seq == held && after == held + 1 && after <= limit,
        seq == held && held < limit ==> out is Some,
{
    let previous_held = seq > 0 && seq - 1 < held;
    if append_place::continues(seq, previous_held, None) && append_place::has_room(seq, 0, limit) {
        Some(seq + 1)
    } else {
        None
    }
}

/// A trimmed run: its first row is the one behind the snapshot, and no later one.
fn first_after(snapshot: u64, seq: u64) -> (out: bool)
    requires seq > snapshot,
    ensures out == (seq == snapshot + 1),
{
    append_place::continues(seq, false, Some(snapshot))
}

/// The rows below the first kept one do not count.
fn trimmed_room(first: u64, held: u64, limit: u64) -> (out: bool)
    requires first + held <= u64::MAX,
    ensures out == (held < limit),
{
    append_place::has_room(first + held, first, limit)
}

}
