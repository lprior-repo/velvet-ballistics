// Model two registrations with the same run, kind and deadline. The caller
// must retain the first generation across removal and pass it back as retired.
// Queue delivery, preservation of that value and clock behavior are outside
// this arithmetic proof.
#[path = "../../crates/vb_runtime/src/shard/timer_authority.rs"]
mod authority;

use vstd::prelude::*;

verus! {

exec fn rearm(current: u64, retired: u64) -> (out: Option<(u64, u64, bool, bool)>)
    ensures
        out.is_some() <==> current + 2 <= u64::MAX && retired + 2 <= u64::MAX,
        match out {
            Some((first, second, stale, live)) => {
                &&& first > current
                &&& first > retired
                &&& second == first + 1
                &&& !stale
                &&& live
            },
            None => true,
        },
{
    let Some(first) = authority::next_generation(current, retired) else {
        return None;
    };
    let Some(second) = authority::next_generation(0, first) else {
        return None;
    };
    let stale = authority::matches_generation(second, first);
    let live = authority::matches_generation(second, second);
    Some((first, second, stale, live))
}

exec fn exhausted(other: u64) -> (out: (Option<u64>, Option<u64>))
    ensures
        out == (None::<u64>, None::<u64>),
{
    (authority::next_generation(u64::MAX, other), authority::next_generation(other, u64::MAX))
}

// A non-wrapping append-only log supplies the real boundary and a strictly
// later schedule. Recovery must reconstruct the same authority from that
// boundary, even if other events were staged before the schedule.
exec fn journal_rearm(cursor: u64, offset: u64, boundary: u64, later: u64) -> (out: Option<
    (u64, u64),
>)
    requires
        cursor + offset == boundary,
        boundary < later,
    ensures
        out.is_some() <==> later < u64::MAX,
        match out {
            Some((first, second)) => {
                &&& first == boundary + 1
                &&& second == later + 1
                &&& first < second
            },
            None => true,
        },
{
    let live = authority::journal_generation(cursor, offset);
    let restored = authority::journal_generation(boundary, 0);
    assert(live == restored);
    let Some(first) = live else {
        return None;
    };
    let Some(second) = authority::journal_generation(later, 0) else {
        return None;
    };
    let stale = authority::matches_generation(second, first);
    assert(!stale);
    Some((first, second))
}

} // verus!
