#[path = "../../crates/vb_storage/src/recovery/replay/attempt_kernel.rs"]
mod attempt_kernel;

use vstd::prelude::*;

verus! {

spec fn attempt_of(row: Option<u16>) -> u16 {
    match row { Some(n) => n, None => 1 }
}

/// Replays rows that carry an attempt and a step. Exactly the rows of the newest
/// attempt take effect, and their steps never go back.
fn replay(rows: &[(Option<u16>, u16)], newest: u16) -> (out: Option<Vec<usize>>)
    requires forall|k: int| 0 <= k < rows@.len() ==> attempt_of((#[trigger] rows@[k]).0) <= newest,
    ensures out matches Some(live) ==> {
        &&& forall|k: int| 0 <= k < rows@.len()
            ==> live@.contains(k as usize) == (attempt_of((#[trigger] rows@[k]).0) == newest)
        &&& forall|a: int, b: int| 0 <= a < b < live@.len()
            ==> live@[a] < live@[b] && live@[b] < rows@.len()
                && rows@[live@[a] as int].1 <= rows@[live@[b] as int].1
    },
{
    let mut live: Vec<usize> = Vec::new();
    let mut last: Option<u16> = None;
    let mut i: usize = 0;
    while i < rows.len()
        invariant
            i <= rows@.len(),
            forall|k: int| 0 <= k < rows@.len() ==> attempt_of((#[trigger] rows@[k]).0) <= newest,
            forall|k: int| 0 <= k < i
                ==> live@.contains(k as usize) == (attempt_of((#[trigger] rows@[k]).0) == newest),
            forall|a: int| 0 <= a < live@.len() ==> (#[trigger] live@[a]) < i,
            last == (if live@.len() == 0 { None } else { Some(rows@[live@.last() as int].1) }),
            forall|a: int, b: int| 0 <= a < b < live@.len()
                ==> live@[a] < live@[b] && rows@[live@[a] as int].1 <= rows@[live@[b] as int].1,
        decreases rows@.len() - i,
    {
        let ghost before = live@;
        if !attempt_kernel::is_stale(rows[i].0, newest) {
            if attempt_kernel::steps_back(last, rows[i].1) {
                return None;
            }
            last = Some(rows[i].1);
            live.push(i);
            proof {
                assert(live@[before.len() as int] == i);
                assert forall|k: int| 0 <= k < i implies #[trigger] live@.contains(k as usize)
                    == before.contains(k as usize) by {
                    if before.contains(k as usize) {
                        let a = choose|a: int| 0 <= a < before.len() && before[a] == k as usize;
                        assert(live@[a] == k as usize);
                    }
                }
            }
        }
        i += 1;
    }
    Some(live)
}

}
