#[path = "../../crates/vb_runtime/src/primitives/collect/page_identity.rs"]
mod page_identity;
use vstd::prelude::*;

verus! {

// Each record supplies a decoded identity and an optional journal page witness.
// No earlier record can hide a later disagreement, even on a page change.
type Row = (u64, u16, u32, Option<u32>);

spec fn belongs(row: Row, run: u64, slot: u16) -> bool {
    row.0 == run && row.1 == slot && (row.3 is Some ==> row.3 == Some(row.2))
}

fn replay_prefix(run: u64, slot: u16, rows: &Vec<Row>) -> (n: usize)
    ensures
        n <= rows@.len(),
        forall|i: int| 0 <= i < n ==> belongs(#[trigger] rows@[i], run, slot),
        n < rows@.len() ==> !belongs(rows@[n as int], run, slot),
{
    let mut i = 0usize;
    while i < rows.len()
        invariant
            i <= rows@.len(),
            forall|k: int| 0 <= k < i ==> belongs(#[trigger] rows@[k], run, slot),
        decreases rows.len() - i,
    {
        let (r, s, page, expected) = rows[i];
        if !page_identity::same_run(r, run) || !page_identity::same_slot(s, slot) {
            return i;
        }
        if let Some(observed) = expected {
            if !page_identity::same_page(page, observed) {
                return i;
            }
        }
        i += 1;
    }
    i
}
}
