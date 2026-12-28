#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (1 <= value <= cap),
))]
#[cfg_attr(flux, flux_rs::sig(fn(value: usize, cap: usize) -> bool[0 < value && value <= cap]))]
pub(crate) const fn bounded(value: usize, cap: usize) -> bool {
    value != 0 && value <= cap
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (1 <= nanos <= 60000000000),
))]
#[cfg_attr(flux, flux_rs::sig(fn(nanos: u128) -> bool[0 < nanos && nanos <= 60000000000]))]
pub(crate) const fn deadline(nanos: u128) -> bool {
    nanos != 0 && nanos <= 60_000_000_000
}

/// An observation ending exactly at the deadline is still usable.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures out == (elapsed <= budget)))]
#[cfg_attr(flux, flux_rs::sig(fn(elapsed: u128, budget: u128) -> bool[elapsed <= budget]))]
pub(crate) const fn on_time(elapsed: u128, budget: u128) -> bool {
    elapsed <= budget
}

/// Unlike a configured limit, an observed field may be empty.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures out == (bytes <= cap)))]
#[cfg_attr(flux, flux_rs::sig(fn(bytes: usize, cap: usize) -> bool[bytes <= cap]))]
pub(crate) const fn fits(bytes: usize, cap: usize) -> bool {
    bytes <= cap
}
