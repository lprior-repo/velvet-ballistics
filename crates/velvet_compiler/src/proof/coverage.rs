#![forbid(unsafe_code)]
#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(r => ensures
    r.is_some() == (same && cursor < limit),
    r.is_some() ==> r.unwrap() as int == cursor as int + 1 && r.unwrap() <= limit,
))]
pub(crate) fn advance(cursor: usize, limit: usize, same: bool) -> Option<usize> {
    if same && cursor < limit {
        cursor.checked_add(1)
    } else {
        None
    }
}

#[cfg(verus_keep_ghost)]
verus! {
    spec fn checked_prefix(matches: Seq<bool>, n: nat) -> bool
        recommends n <= matches.len()
        decreases n
    {
        n == 0 || (matches[n-1] && checked_prefix(matches,(n-1) as nat))
    }

    proof fn complete(matches: Seq<bool>, n: nat)
        requires n <= matches.len(), checked_prefix(matches,n),
        ensures forall|i:int| 0 <= i < n ==> #[trigger] matches[i],
        decreases n
    {
        if n > 0 {
            complete(matches,(n-1) as nat);
        }
    }
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(r => ensures
    r.is_some() ==> 0 <= r.unwrap() && r.unwrap() == times * seconds,
    r.is_none() ==> times < 0 || seconds < 0 || times * seconds > i64::MAX,
))]
pub(crate) fn delay(times: i64, seconds: i64) -> Option<i64> {
    if times < 0 || seconds < 0 {
        None
    } else {
        times.checked_mul(seconds)
    }
}
