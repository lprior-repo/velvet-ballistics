#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures out == (used <= cap)))]
#[cfg_attr(flux, flux_rs::sig(fn(used: u64, cap: u64) -> bool[used <= cap]))]
pub(super) const fn within(used: u64, cap: u64) -> bool {
    used <= cap
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures out == (0 < used && used <= cap)))]
#[cfg_attr(flux, flux_rs::sig(fn(used: u64, cap: u64) -> bool[0 < used && used <= cap]))]
pub(super) const fn positive(used: u64, cap: u64) -> bool {
    used != 0 && within(used, cap)
}
