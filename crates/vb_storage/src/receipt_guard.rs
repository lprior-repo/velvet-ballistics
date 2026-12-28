#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures out == (count < cap)))]
#[cfg_attr(flux, flux_rs::sig(fn(count: u32, cap: u32) -> bool[count < cap]))]
pub(crate) const fn room(count: u32, cap: u32) -> bool {
    count < cap
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures out == (size <= limit)))]
#[cfg_attr(flux, flux_rs::sig(fn(size: usize, limit: usize) -> bool[size <= limit]))]
pub(crate) const fn bounded(size: usize, limit: usize) -> bool {
    size <= limit
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures out == (input && digest && ordinal > 0)))]
pub(crate) const fn intact(input: bool, digest: bool, ordinal: u64) -> bool {
    input && digest && ordinal != 0
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures out == (complete && equal)))]
pub(crate) const fn reusable(complete: bool, equal: bool) -> bool {
    complete && equal
}
