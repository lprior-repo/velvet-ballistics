#[path = "../../crates/vb_runtime/src/shard/journal_ledger.rs"]
mod journal_ledger;

use vstd::prelude::*;

verus! {

pub open spec fn total(batches: Seq<(u64, u64)>, upto: int) -> int
    decreases upto,
{
    if upto <= 0 { 0 } else { total(batches, upto - 1) + batches[upto - 1].1 }
}

/// A run that writes batches of (rows, bytes) as the shard does: count first,
/// refuse, then write. Each batch gets sequence numbers that no earlier batch
/// had, and the bytes written never pass the budget.
fn write(batches: &[(u64, u64)], budget: Option<u64>) -> (out: (Vec<u64>, u64))
    ensures
        out.0@.len() <= batches@.len(),
        budget matches Some(limit) ==> out.1 <= limit,
        out.1 == total(batches@, out.0@.len() as int),
        forall|i: int, j: int| 0 <= i < j < out.0@.len() ==>
            #[trigger] out.0@[i] + batches@[i].0 <= #[trigger] out.0@[j],
{
    let mut starts: Vec<u64> = Vec::new();
    let mut seq: u64 = 0;
    let mut bytes: u64 = 0;
    let mut i: usize = 0;
    while i < batches.len()
        invariant
            i <= batches@.len(), starts@.len() == i,
            budget matches Some(limit) ==> bytes <= limit,
            bytes == total(batches@, i as int),
            forall|k: int| 0 <= k < i ==> #[trigger] starts@[k] + batches@[k].0 <= seq,
            forall|k: int, j: int| 0 <= k < j < i ==>
                #[trigger] starts@[k] + batches@[k].0 <= #[trigger] starts@[j],
        decreases batches@.len() - i,
    {
        let (rows, size) = batches[i];
        let (next, projected) = match (journal_ledger::advance(seq, rows), journal_ledger::advance(bytes, size)) {
            (Some(next), Some(projected)) => (next, projected),
            _ => return (starts, bytes),
        };
        if journal_ledger::over_budget(projected, budget) {
            return (starts, bytes);
        }
        starts.push(seq);
        seq = next;
        bytes = projected;
        i += 1;
    }
    (starts, bytes)
}

}
