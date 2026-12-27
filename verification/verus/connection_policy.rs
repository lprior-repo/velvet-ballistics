#[path = "../../crates/vb_ipc/src/server/connection_policy.rs"]
mod connection_policy;

use connection_policy::Room;
use vstd::prelude::*;

verus! {

/// One accept turn over `line` newcomers. The table never overflows, only
/// connections from before the turn are displaced, and a table of any size
/// takes in at least one newcomer.
fn take_in(held: usize, places: usize, line: usize) -> (out: (usize, usize, usize))
    requires 0 < places, held <= places,
    ensures
        out.0 <= places,
        out.1 <= line,
        out.2 <= held,
        out.0 + out.2 == held + out.1,
        line > 0 ==> out.1 > 0,
        out.1 < line ==> out.1 == places,
{
    let mut now = held;
    let mut fresh: usize = 0;
    let mut displaced: usize = 0;
    while fresh < line
        invariant_except_break
            true,
        invariant
            0 < places, held <= places, now <= places, fresh <= line, fresh <= now,
            now + displaced == held + fresh,
            displaced <= held,
            displaced > 0 ==> now == places,
        ensures
            fresh < line ==> fresh == places,
        decreases line - fresh,
    {
        match connection_policy::room(now, fresh, places) {
            Room::Free => { now += 1; },
            Room::Displace => { displaced += 1; },
            Room::Wait => { break; },
        }
        fresh += 1;
    }
    (now, fresh, displaced)
}

/// Bytes of one frame arrive at `times`, one by one. The clock the limit is
/// measured from is the time of the first, however many follow.
fn frame_clock(times: &[u64], idle_since: u64) -> (clock: u64)
    ensures
        times@.len() > 0 ==> clock == times@[0],
        times@.len() == 0 ==> clock == idle_since,
{
    let mut clock = idle_since;
    let mut buffered: usize = 0;
    while buffered < times.len()
        invariant
            buffered <= times@.len(),
            buffered > 0 ==> clock == times@[0],
            buffered == 0 ==> clock == idle_since,
        decreases times@.len() - buffered,
    {
        if connection_policy::starts_clock(buffered) {
            clock = times[buffered];
        }
        buffered += 1;
    }
    clock
}

}
