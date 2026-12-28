#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == !(step <= owner || step >= join),
))]
#[cfg_attr(flux, flux_rs::sig(fn(owner: u16, step: u16, join: u16) -> bool[owner < step && step < join]))]
pub(super) const fn interior(owner: u16, step: u16, join: u16) -> bool {
    owner < step && step < join
}

// Fold over unsorted sibling entries. The join is the initial upper bound.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == bound || out == candidate,
    out <= bound,
    candidate > entry ==> out <= candidate,
    out != bound ==> out > entry,
))]
#[cfg_attr(flux, flux_rs::sig(fn(entry: u16, bound: u16, candidate: u16) -> u16{v: (v == bound || v == candidate) && v <= bound && (candidate <= entry || v <= candidate) && (v == bound || v > entry)}))]
pub(super) const fn tighten(entry: u16, bound: u16, candidate: u16) -> u16 {
    if candidate > entry && candidate < bound {
        candidate
    } else {
        bound
    }
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == !(target < entry || target >= bound),
))]
#[cfg_attr(flux, flux_rs::sig(fn(entry: u16, target: u16, bound: u16) -> bool[entry <= target && target < bound]))]
pub(super) const fn in_lane(entry: u16, target: u16, bound: u16) -> bool {
    entry <= target && target < bound
}
