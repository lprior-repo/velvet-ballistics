#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

/// The smaller of two limits. A missing limit does not limit.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (match (a, b) {
        (Some(x), Some(y)) => if x <= y { a } else { b },
        (Some(_), None) => a,
        (None, _) => b,
    }),
))]
pub(crate) const fn tighter(a: Option<u32>, b: Option<u32>) -> Option<u32> {
    match (a, b) {
        (Some(x), Some(y)) if y < x => b,
        (Some(_), _) => a,
        (None, _) => b,
    }
}

/// The number of waiting commands after one more, or nothing when the run may
/// not have one more.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (if waiting < u32::MAX && (limit is Some ==> waiting < limit->0) {
        Some((waiting + 1) as u32)
    } else {
        None
    }),
))]
pub(crate) const fn one_more(waiting: u32, limit: Option<u32>) -> Option<u32> {
    match limit {
        Some(limit) if waiting >= limit => None,
        _ => waiting.checked_add(1),
    }
}

/// The number of waiting commands after one left, or nothing when the last one
/// left and the entry of the run goes. A count of zero stays as it is.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (if waiting == 1 { None }
        else if waiting == 0 { Some(0) }
        else { Some((waiting - 1) as u32) }),
))]
pub(crate) const fn one_less(waiting: u32) -> Option<u32> {
    if waiting == 1 {
        return None;
    }
    Some(waiting.saturating_sub(1))
}
