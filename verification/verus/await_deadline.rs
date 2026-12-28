// A timed wait or ask is armed once and restored after any number of restarts.
// The wall clock is an input; that it matches real time is not proved here.
#[path = "../../crates/vb_runtime/src/shard/await_deadline.rs"]
mod await_deadline;

use vstd::prelude::*;

verus! {

// Restart at `later` on an honest clock: the timer fires at the deadline fixed when
// it was armed, at most one millisecond late, or at once if that time has passed.
pub fn restart_keeps_the_deadline(armed: u64, full: u64, later: u64) -> (fires: u64)
    requires
        armed + full < u64::MAX,
        armed <= later,
        later + full < u64::MAX,
    ensures
        later <= armed + full ==> armed + full <= fires <= armed + full + 1,
        later > armed + full ==> fires == later,
{
    let deadline = await_deadline::due_at(armed, full);
    let left = await_deadline::remaining_ms(later, deadline, full);
    later + left
}

// A second restart gives the same bound as the first: the row is not rewritten.
pub fn two_restarts_do_not_add_up(armed: u64, full: u64, first: u64, second: u64) -> (out: (u64, u64))
    requires
        armed + full < u64::MAX,
        armed <= first <= second <= armed + full,
        second + full < u64::MAX,
    ensures
        armed + full <= out.0 <= armed + full + 1,
        armed + full <= out.1 <= armed + full + 1,
{
    (restart_keeps_the_deadline(armed, full, first), restart_keeps_the_deadline(armed, full, second))
}

// Any clock, also one set back: never more than the full length from the restart.
pub fn any_clock_is_bounded(now: u64, deadline: u64, full: u64) -> (left: u64)
    ensures
        left <= full,
{
    await_deadline::remaining_ms(now, deadline, full)
}

} // verus!
