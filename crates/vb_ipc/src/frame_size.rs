#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

/// A payload may be as long as the limit, and no longer.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures out == (payload <= limit)))]
#[cfg_attr(flux, flux_rs::sig(fn(payload: usize, limit: usize) -> bool[payload <= limit]))]
pub(crate) const fn admitted(payload: usize, limit: usize) -> bool {
    payload <= limit
}

/// The length of a whole frame, or nothing when no buffer can be that long.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (if header + payload <= usize::MAX { Some((header + payload) as usize) } else { None }),
))]
pub(crate) const fn total(header: usize, payload: usize) -> Option<usize> {
    header.checked_add(payload)
}

/// How many bytes a connection may still read before the next decision.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (if buffered < goal { goal - buffered } else { 0 }),
))]
pub(crate) const fn missing(buffered: usize, goal: usize) -> usize {
    goal.saturating_sub(buffered)
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures out == (actual == declared)))]
#[cfg_attr(flux, flux_rs::sig(fn(actual: usize, declared: usize) -> bool[actual == declared]))]
pub(crate) const fn complete(actual: usize, declared: usize) -> bool {
    actual == declared
}
