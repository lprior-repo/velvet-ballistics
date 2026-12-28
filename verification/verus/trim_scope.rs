#[path = "../../crates/vb_storage/src/keys/trim_scope.rs"]
mod trim_scope;

use vstd::prelude::*;

verus! {

spec fn tally(keys: Seq<(u64, u64)>, end: int, cutoff: u64) -> int
    recommends 0 <= end <= keys.len()
    decreases end,
{
    if end <= 0 { 0 } else {
        tally(keys, end - 1, cutoff) + if keys[end - 1].1 < cutoff { 1int } else { 0int }
    }
}

/// No ordering assumption: every earlier event contributes once. A foreign
/// key stops the scan with exactly the prefix count, never a partial success.
fn scan(run: u64, cutoff: u64, keys: &[(u64, u64)]) -> (result: (usize, u64))
    ensures
        result.0 <= keys@.len(),
        forall|k: int| 0 <= k < result.0 ==> #[trigger] keys@[k].0 == run,
        result.0 < keys@.len() ==> keys@[result.0 as int].0 != run,
        result.1 == tally(keys@, result.0 as int, cutoff),
{
    let mut i = 0usize;
    let mut count = 0u64;
    while i < keys.len()
        invariant
            count <= i <= keys@.len(),
            forall|k: int| 0 <= k < i ==> #[trigger] keys@[k].0 == run,
            count == tally(keys@, i as int, cutoff),
        decreases keys@.len() - i,
    {
        let (owner, seq) = keys[i];
        if !trim_scope::owns_key(owner, run) {
            return (i, count);
        }
        assert(i < u64::MAX) by { assert(usize::MAX <= u64::MAX); }
        count = trim_scope::count_event(count, seq, cutoff);
        i += 1;
    }
    (i, count)
}

}
