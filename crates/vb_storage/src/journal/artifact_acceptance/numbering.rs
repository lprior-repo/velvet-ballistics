#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

/// The number of the last accepted artifact, or zero when none was accepted.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (match counter { Some(last) => last, None => 0 }),
))]
pub(super) const fn last_issued(counter: Option<u64>) -> u64 {
    match counter {
        Some(last) => last,
        None => 0,
    }
}

/// The number of the next accepted artifact, or nothing when no larger one is
/// left.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (if last < u64::MAX { Some((last + 1) as u64) } else { None }),
))]
pub(super) const fn next_number(last: u64) -> Option<u64> {
    last.checked_add(1)
}
