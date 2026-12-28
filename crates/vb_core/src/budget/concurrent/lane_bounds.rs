#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures out == (start < end)))]
#[cfg_attr(flux, flux_rs::sig(fn(start: usize, end: usize) -> bool[start < end]))]
pub(super) const fn forward(start: usize, end: usize) -> bool {
    start < end
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures out == (start < step && step < join)))]
#[cfg_attr(flux, flux_rs::sig(fn(start: usize, step: usize, join: usize) -> bool[start < step && step < join]))]
pub(super) const fn inside(start: usize, step: usize, join: usize) -> bool {
    forward(start, step) && forward(step, join)
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures out == (count > 0)))]
#[cfg_attr(flux, flux_rs::sig(fn(count: usize) -> bool[count > 0]))]
pub(super) const fn nonempty(count: usize) -> bool {
    count != 0
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures out == (step == boundary)))]
#[cfg_attr(flux, flux_rs::sig(fn(step: usize, boundary: usize) -> bool[step == boundary]))]
pub(super) const fn stops(step: usize, boundary: usize) -> bool {
    step == boundary
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures out == (same_owner && routes_to_join)))]
pub(super) const fn end(same_owner: bool, routes_to_join: bool) -> bool {
    same_owner && routes_to_join
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures out == (!lane || (!empty && !hits_join))))]
pub(super) const fn ordinary(lane: bool, empty: bool, hits_join: bool) -> bool {
    !(lane && (empty || hits_join))
}
