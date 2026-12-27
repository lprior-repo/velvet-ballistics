#[path = "../../crates/vb_runtime/src/runtime/retry_recovery/validation/tail_kernel.rs"]
mod tail_kernel;

use tail_kernel::{Phase, TailRow};
use vstd::prelude::*;

verus! {

spec fn row_of(place: int) -> TailRow {
    if place == 0 { TailRow::StepStarted }
    else if place == 1 { TailRow::WaitResolved }
    else { TailRow::ActionScheduled }
}

/// A tail that lets the action run again is exactly start, end of wait and, at
/// most once, the next schedule, with no row missing between them. So one timer
/// never schedules two attempts.
fn read(rows: &[(TailRow, u64)], timer: u64) -> (out: bool)
    ensures out ==> 2 <= rows@.len() <= 3
        && forall|k: int| 0 <= k < rows@.len()
            ==> (#[trigger] rows@[k]).0 == row_of(k) && rows@[k].1 == timer + 1 + k,
{
    let mut at = Phase::TimerSet;
    let mut last = timer;
    let mut i: usize = 0;
    while i < rows.len()
        invariant
            i <= rows@.len(), i <= 3, last == timer + i,
            at == (if i == 0 { Phase::TimerSet } else if i == 1 { Phase::Started }
                else if i == 2 { Phase::Waited } else { Phase::Scheduled }),
            forall|k: int| 0 <= k < i
                ==> (#[trigger] rows@[k]).0 == row_of(k) && rows@[k].1 == timer + 1 + k,
        decreases rows@.len() - i,
    {
        if !tail_kernel::is_next(last, rows[i].1) {
            return false;
        }
        match tail_kernel::after(at, rows[i].0) {
            Some(next) => at = next,
            None => return false,
        }
        last = rows[i].1;
        i += 1;
    }
    tail_kernel::may_run(at)
}

}
