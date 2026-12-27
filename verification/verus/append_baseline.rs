#[path = "../../crates/vb_storage/src/journal/append_baseline.rs"]
mod append_baseline;

use vstd::prelude::*;

verus! {

/// A trimmed run: the rows below `first` were removed after a snapshot at or
/// above them. No append reaches a removed row, and every row that the run
/// still needs, up to the one behind its snapshot, may be written.
fn append(snapshot: u64, first: Option<u64>, seq: u64) -> (out: bool)
    requires first matches Some(first) ==> first <= snapshot + 1,
    ensures
        out && first is Some ==> seq >= first->0 || seq >= snapshot,
        out && first is None ==> seq >= snapshot,
        seq > snapshot ==> out,
        first matches Some(first) && first <= snapshot && seq < first ==> !out,
{
    append_baseline::may_append(seq, append_baseline::baseline(snapshot, first))
}

/// Writing allowed rows never moves the baseline down.
fn stays(snapshot: u64, first: Option<u64>, seq: u64) -> (out: (u64, u64))
    ensures out.0 <= out.1,
{
    let before = append_baseline::baseline(snapshot, first);
    if !append_baseline::may_append(seq, before) {
        return (before, before);
    }
    let lowest = match first { Some(first) => if seq < first { seq } else { first }, None => seq };
    (before, append_baseline::baseline(snapshot, Some(lowest)))
}

}
