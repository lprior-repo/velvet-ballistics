#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures out == (size <= cap)))]
#[cfg_attr(flux, flux_rs::sig(fn(size: u32, cap: u32) -> bool[size <= cap]))]
pub(crate) const fn fits_payload(size: u32, cap: u32) -> bool {
    size <= cap
}
