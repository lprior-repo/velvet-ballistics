#[path = "../../crates/vb_storage/src/batch/stage_guard.rs"]
mod stage_guard;

use stage_guard::Growth;
use vstd::prelude::*;

verus! {

pub open spec fn total(rows: Seq<u64>, taken: Seq<bool>) -> int
    decreases rows.len(),
{
    if rows.len() == 0 { 0 } else {
        total(rows.drop_last(), taken.drop_last()) + if taken.last() { rows.last() as int } else { 0int }
    }
}

/// Stages rows one by one and goes on after a refusal. The recorded size is
/// always the exact size of the rows that were taken, and it never passes the
/// limit.
fn stage(rows: &[u64], limit: Option<u64>) -> (out: (u64, Ghost<Seq<bool>>))
    ensures
        out.1@.len() == rows@.len(),
        out.0 == total(rows@, out.1@),
        limit matches Some(max) ==> out.0 <= max,
{
    let mut held: u64 = 0;
    let ghost mut taken: Seq<bool> = Seq::empty();
    let mut i: usize = 0;
    while i < rows.len()
        invariant
            i <= rows@.len(), taken.len() == i,
            held == total(rows@.take(i as int), taken),
            limit matches Some(max) ==> held <= max,
        decreases rows@.len() - i,
    {
        let ghost before = taken;
        let next = stage_guard::grow(held, rows[i], limit);
        assert(rows@.take(i + 1).drop_last() =~= rows@.take(i as int));
        match next {
            Growth::Fits(bytes) => {
                held = bytes;
                proof { taken = taken.push(true); }
            },
            _ => { proof { taken = taken.push(false); } },
        }
        assert(taken.drop_last() =~= before);
        i += 1;
    }
    assert(rows@.take(i as int) =~= rows@);
    (held, Ghost(taken))
}

}
