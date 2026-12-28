#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures out == (count <= limit)))]
#[cfg_attr(flux, flux_rs::sig(fn(count: usize, limit: usize) -> bool[count <= limit]))]
pub(super) const fn admits(count: usize, limit: usize) -> bool {
    count <= limit
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures out == (cursor < count)))]
#[cfg_attr(flux, flux_rs::sig(fn(cursor: usize, count: usize) -> bool[cursor < count]))]
pub(super) const fn has_item(cursor: usize, count: usize) -> bool {
    cursor < count
}
