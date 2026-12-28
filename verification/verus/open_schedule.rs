#[path = "../../crates/vb_runtime/src/recovery/full/schedule_kernel.rs"]
mod schedule_kernel;

use schedule_kernel::Row;
use vstd::prelude::*;

verus! {

/// The schedule that a recovered run waits for is the last one of its step, and no row
/// behind it resolved its attempt.
fn open(rows: &[Row]) -> (out: Option<(u64, u16)>)
    ensures
        out matches Some((seq, attempt)) ==> exists|k: int| 0 <= k < rows@.len()
            && #[trigger] rows@[k] == (Row::Scheduled { seq, attempt }) && attempt != 0
            && forall|j: int| k < j < rows@.len() ==> (#[trigger] rows@[j]) is Resolved
                && rows@[j] != (Row::Resolved { attempt }),
{
    let mut at: Option<(u64, u16)> = None;
    let mut i: usize = 0;
    while i < rows.len()
        invariant
            i <= rows@.len(),
            at matches Some((seq, attempt)) ==> exists|k: int| 0 <= k < i
                && #[trigger] rows@[k] == (Row::Scheduled { seq, attempt }) && attempt != 0
                && forall|j: int| k < j < i ==> (#[trigger] rows@[j]) is Resolved
                    && rows@[j] != (Row::Resolved { attempt }),
        decreases rows@.len() - i,
    {
        let ghost before = at;
        at = schedule_kernel::after(at, rows[i]);
        proof {
            if at is Some {
                let (seq, attempt) = at->0;
                if rows@[i as int] is Scheduled {
                    assert(rows@[i as int] == (Row::Scheduled { seq, attempt }));
                } else {
                    assert(before == at);
                    let k = choose|k: int| 0 <= k < i
                        && #[trigger] rows@[k] == (Row::Scheduled { seq, attempt }) && attempt != 0
                        && forall|j: int| k < j < i ==> (#[trigger] rows@[j]) is Resolved
                            && rows@[j] != (Row::Resolved { attempt });
                    assert(rows@[k] == (Row::Scheduled { seq, attempt }));
                }
            }
        }
        i += 1;
    }
    at
}

/// A deadline that is dropped when a row at `seq` is scheduled is never asked for again: the
/// open schedule only moves on.
fn dropped_for_good(names: u64, seq: u64, later: u64) -> (out: bool)
    requires later >= seq,
    ensures out ==> names != later,
{
    !schedule_kernel::still_counts(names, seq)
}

}
