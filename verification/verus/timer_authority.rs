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
        out == (None, None),
{
    (authority::next_generation(u64::MAX, other), authority::next_generation(other, u64::MAX))
}

} // verus!
