#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

/// Whether a run may go on after it has used `used` of a budget dimension.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures out == (used <= limit)))]
#[cfg_attr(flux, flux_rs::sig(fn(used: u64, limit: u64) -> bool[used <= limit]))]
pub(crate) const fn within(used: u64, limit: u64) -> bool {
    used <= limit
}

/// The first attempt of an action is not a retry.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (attempt == 0 || attempt - 1 <= retries),
))]
pub(crate) const fn retries_within(attempt: u16, retries: u16) -> bool {
    attempt.saturating_sub(1) <= retries
}

/// The steps that the next tick may take, or nothing when the run has used all
/// of its transitions.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (if executed >= limit { None }
        else if tick <= limit - executed { Some(tick) }
        else { Some((limit - executed) as u64) }),
))]
pub(crate) const fn steps_for_tick(limit: u64, executed: u64, tick: u64) -> Option<u64> {
    match limit.checked_sub(executed) {
        None | Some(0) => None,
        Some(left) if tick <= left => Some(tick),
        Some(left) => Some(left),
    }
}
