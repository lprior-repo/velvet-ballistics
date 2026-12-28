#[path = "../../crates/vb_storage/src/event_parity.rs"]
mod event_parity;
use event_parity::Parity;
use vstd::prelude::*;
verus! {
struct Entry { run: u64, seq: u64, attempt: bool, schema_one: bool, exact: bool, shared: bool }

spec fn accepted(e: Entry) -> bool {
    e.run > 0 && e.seq < u64::MAX && e.attempt && (e.exact || (e.schema_one && e.shared))
}

/// Strict writers never need legacy aliases. Every accepted non-exact read
/// has a backward-compatible classification, not an exact one.
fn decode_prefix(entries: Vec<Entry>) -> (cut: usize)
    ensures cut <= entries@.len(),
        forall|j: int| 0 <= j < cut ==> accepted(#[trigger] entries@[j]),
        cut < entries@.len() ==> !accepted(entries@[cut as int]),
{
    let mut i = 0usize;
    while i < entries.len()
        invariant i <= entries@.len(),
            forall|j: int| 0 <= j < i ==> accepted(#[trigger] entries@[j]),
        decreases entries@.len() - i,
    {
        let e = &entries[i];
        let read = event_parity::parity(true, e.exact, e.schema_one && e.shared);
        let write = event_parity::parity(true, e.exact, false);
        let class = event_parity::parity(e.schema_one, e.exact, e.shared);
        assert(write is Exact ==> read is Exact);
        if matches!(read, Parity::Mismatch) || !event_parity::valid_event(e.run, e.seq, e.attempt) {
            return i;
        }
        assert(!(write is Exact) ==> class is Shared);
        i += 1;
    }
    i
}
}
