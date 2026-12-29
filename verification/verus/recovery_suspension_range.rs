#[path = "../../crates/vb_runtime/src/recovery/full/suspended/recovery_suspension_range.rs"]
mod recovery_suspension_range;

use vstd::prelude::*;

verus! {
fn scheduled_wait(first: u64, seq: u64, last: u64, pc: u16, step: u16,
                  until: bool, timed: bool, successor: bool) -> (ok: bool)
    ensures
        ok ==> first <= seq <= last && pc == step && successor && (until || timed),
        first > last ==> !ok,
        first <= last && (seq == first || seq == last) && pc == step && successor
            && (until || timed) ==> ok,
{
    let in_range = recovery_suspension_range::contains(first, seq, last);
    recovery_suspension_range::timer(pc, step, until, timed, successor, in_range)
}

fn event_wait(running: bool, waiting: bool, timed: bool, scheduled: bool, started: bool) -> (ok: bool)
    ensures
        timed || scheduled || !started ==> !ok,
        !timed && !scheduled && started ==> ok == (running || waiting),
{
    recovery_suspension_range::open_event(running, waiting, !timed, scheduled, started)
}
}
