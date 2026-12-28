#[path = "../../crates/vb_runtime/src/recovery/readers/ending_kernel.rs"]
mod ending_kernel;

use ending_kernel::{Ending, Row};
use vstd::prelude::*;

verus! {

spec fn attempt_of(row: Row) -> int {
    match row {
        Row::Ended(n) => n as int,
        Row::Expired(n) => n as int,
        Row::Carries(Some(n)) => n as int,
        Row::Carries(None) => 0,
    }
}

/// Whether `n` is the newest attempt that any row names. A run starts in its first.
spec fn is_newest(rows: Seq<Row>, n: int) -> bool {
    &&& n >= 1
    &&& forall|k: int| 0 <= k < rows.len() ==> attempt_of(#[trigger] rows[k]) <= n
    &&& n == 1 || exists|k: int| 0 <= k < rows.len() && attempt_of(#[trigger] rows[k]) == n
}

/// A reader that sees the rows one by one says that the run is over exactly when a reader
/// of all of them would: some row ended the newest attempt, wherever it stands, or the last
/// row is the expiry of a question of that attempt. An end of an attempt that a later one
/// followed does not count.
fn over(rows: &[Row]) -> (out: (u16, bool))
    ensures
        is_newest(rows@, out.0 as int),
        out.1 <==> (exists|k: int| 0 <= k < rows@.len() && #[trigger] rows@[k] == Row::Ended(out.0))
            || (rows@.len() > 0 && rows@[rows@.len() - 1] == Row::Expired(out.0)),
{
    let mut at = ending_kernel::first();
    let mut i: usize = 0;
    while i < rows.len()
        invariant
            i <= rows@.len(),
            is_newest(rows@.subrange(0, i as int), at.attempt as int),
            at.ended matches Some(n) ==> n <= at.attempt
                && exists|k: int| 0 <= k < i && #[trigger] rows@[k] == Row::Ended(n),
            forall|k: int| 0 <= k < i ==> (#[trigger] rows@[k] matches Row::Ended(m)
                ==> at.ended is Some && m <= at.ended->0),
            at.expired matches Some(n) ==> i > 0 && rows@[i - 1] == Row::Expired(n),
            i > 0 ==> (rows@[i - 1] matches Row::Expired(n) ==> at.expired == Some(n)),
        decreases rows@.len() - i,
    {
        let ghost before = at;
        let ghost seen = rows@.subrange(0, i as int);
        at = ending_kernel::after(at, rows[i]);
        proof {
            let now = rows@.subrange(0, i + 1);
            assert forall|k: int| 0 <= k < now.len() implies attempt_of(#[trigger] now[k]) <= at.attempt by {
                if k < i { assert(now[k] == seen[k]); }
            }
            if at.attempt != 1 {
                if attempt_of(rows@[i as int]) == at.attempt {
                    assert(attempt_of(now[i as int]) == at.attempt);
                } else {
                    let k = choose|k: int| 0 <= k < seen.len() && attempt_of(#[trigger] seen[k]) == before.attempt;
                    assert(attempt_of(now[k]) == at.attempt);
                }
            }
            if at.ended is Some {
                if rows@[i as int] == Row::Ended(at.ended->0) {
                } else {
                    let k = choose|k: int| 0 <= k < i && #[trigger] rows@[k] == Row::Ended(before.ended->0);
                    assert(rows@[k] == Row::Ended(at.ended->0));
                }
            }
        }
        i += 1;
    }
    proof {
        assert(rows@.subrange(0, i as int) =~= rows@);
        assert forall|k: int| 0 <= k < rows@.len() && #[trigger] rows@[k] == Row::Ended(at.attempt)
            implies at.ended == Some(at.attempt) by { assert(rows@[k] matches Row::Ended(m)); }
    }
    (at.attempt, ending_kernel::is_over(at))
}

}
