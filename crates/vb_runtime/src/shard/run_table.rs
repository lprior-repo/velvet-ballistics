#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

/// The runs that a shard holds: those in its table and those that are out for
/// a step. The sum stops at the largest number, so it never looks smaller.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (if stored + away <= usize::MAX { (stored + away) as usize } else { usize::MAX }),
))]
pub(crate) const fn held(stored: usize, away: usize) -> usize {
    stored.saturating_add(away)
}

/// Whether a table of `capacity` places has one for a run that is not in it.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures out == (held < capacity)))]
#[cfg_attr(flux, flux_rs::sig(fn(held: usize, capacity: usize) -> bool[held < capacity]))]
pub(crate) const fn has_room(held: usize, capacity: usize) -> bool {
    held < capacity
}
