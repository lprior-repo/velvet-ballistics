#[path = "../../crates/vb_runtime/src/runtime/retry_recovery/timer_kernel.rs"]
mod timer_kernel;

use timer_kernel::{Row, Tail};
use vstd::prelude::*;

verus! {

/// Row `timer` is a retry timer and nothing behind it, up to `upto`, retired it.
spec fn counts(rows: Seq<Row>, timer: int, upto: int) -> bool {
    &&& 0 <= timer < upto
    &&& rows[timer] is Timer
    &&& forall|k: int| timer < k < upto ==> (#[trigger] rows[k]) is Other
}

/// The timer that a recovery looks at is the last one, unless an operator retried the run
/// behind it, and the rows counted behind it are all there are. So a run waits for a timer
/// only when that timer is the last row.
fn behind(rows: &[Row]) -> (out: Tail)
    ensures
        out matches Tail::Rows(n) ==> n <= 3 && counts(rows@, rows@.len() - 1 - n, rows@.len() as int),
        out is Over ==> exists|timer: int| timer < rows@.len() - 4
            && #[trigger] counts(rows@, timer, rows@.len() as int),
        out is Absent ==> forall|timer: int| !#[trigger] counts(rows@, timer, rows@.len() as int),
{
    let mut at = Tail::Absent;
    let mut i: usize = 0;
    let ghost mut timer: int = 0;
    let ghost mut stop: int = -1;
    while i < rows.len()
        invariant
            i <= rows@.len(),
            at matches Tail::Rows(n) ==> n <= 3 && timer == i - 1 - n && counts(rows@, timer, i as int),
            at is Over ==> timer < i - 4 && counts(rows@, timer, i as int),
            at is Absent ==> -1 <= stop < i && (stop >= 0 ==> rows@[stop] is Checkpoint)
                && forall|k: int| stop < k < i ==> (#[trigger] rows@[k]) is Other,
        decreases rows@.len() - i,
    {
        at = timer_kernel::after(at, rows[i]);
        proof {
            if rows@[i as int] is Timer { timer = i as int; }
            if rows@[i as int] is Checkpoint { stop = i as int; }
        }
        i += 1;
    }
    proof {
        if at is Absent {
            assert forall|t: int| !#[trigger] counts(rows@, t, rows@.len() as int) by {
                if counts(rows@, t, rows@.len() as int) {
                    if t < stop { assert(rows@[stop] is Other); }
                    if t > stop { assert(rows@[t] is Other); }
                }
            }
        }
    }
    at
}

}
