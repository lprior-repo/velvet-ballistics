#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures out == (bytes <= limit)))]
#[cfg_attr(flux, flux_rs::sig(fn(bytes: usize, limit: usize) -> bool[bytes <= limit]))]
pub(crate) const fn bounded(bytes: usize, limit: usize) -> bool {
    bytes <= limit
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures out == (bytes > 0)))]
#[cfg_attr(flux, flux_rs::sig(fn(bytes: usize) -> bool[bytes > 0]))]
pub(crate) const fn nonempty(bytes: usize) -> bool {
    bytes != 0
}
