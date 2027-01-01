//! Scalar kernel used by the induction checker.
#![forbid(unsafe_code)]
#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(r => ensures
    r.is_some() ==> (r.unwrap() as int) == -(x as int) - (if constant {1int} else {0int}),
    r.is_none() ==> !constant && x == i64::MIN,
))]
pub(crate) fn negate(x: i64, constant: bool) -> Option<i64> {
    if constant {
        if x == i64::MIN {
            return Some(i64::MAX);
        }
        0_i64.checked_sub(x)?.checked_sub(1)
    } else {
        0_i64.checked_sub(x)
    }
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(r => ensures
    r.is_some() ==> (r.unwrap() as int) == (acc as int) + (factor as int) * (value as int),
))]
pub(crate) fn sum(acc: i128, factor: i64, value: i64) -> Option<i128> {
    let product = i128::from(factor).checked_mul(i128::from(value))?;
    acc.checked_add(product)
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(r => ensures
    r.is_some() ==> (r.unwrap() as int) == (now as int) - (after as int) -
        (if constant {1int} else {0int}),
))]
pub(crate) fn progress(now: i64, after: i64, constant: bool) -> Option<i128> {
    let diff = i128::from(now).checked_sub(i128::from(after))?;
    if constant {
        diff.checked_sub(1)
    } else {
        Some(diff)
    }
}

#[cfg(verus_keep_ghost)]
verus! {
    proof fn strict_guard(c:int, terms:int)
        ensures c+terms < 0 <==> (-c-1)+(-terms)>=0,
    {}

    proof fn bounded_trace(ranks:Seq<int>, index:nat)
        requires index < ranks.len(), ranks[0] >= 0,
                 forall |i:int| 0 <= i < index ==> 0 <= ranks[i+1] < #[trigger] ranks[i],
        ensures 0 <= ranks[index as int], ranks[index as int] + index <= ranks[0],
                index <= ranks[0],
        decreases index
    {
        if index > 0 {
            bounded_trace(ranks, (index - 1) as nat);
            assert(0 <= ranks[index as int] < ranks[index-1]);
        }
    }
}
