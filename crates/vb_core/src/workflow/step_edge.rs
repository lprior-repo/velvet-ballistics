#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

/// One replayed step transition. A repeat of the same step is a re-entry that
/// attempt and fence rules judge, so it is not a jump. Any other transition
/// must be a direct control successor of the previous step in the plan.
#[must_use]
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (next == previous || successor_found),
))]
#[cfg_attr(flux, flux_rs::sig(fn(previous: u16, next: u16, found: bool) -> bool[next == previous || found]))]
pub const fn step_edge_allowed(previous: u16, next: u16, successor_found: bool) -> bool {
    next == previous || successor_found
}
