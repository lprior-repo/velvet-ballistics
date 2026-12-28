#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures out == (actual <= limit)))]
#[cfg_attr(flux, flux_rs::sig(fn(actual: u32, limit: u32) -> bool[actual <= limit]))]
pub(crate) const fn input_fits(actual: u32, limit: u32) -> bool {
    actual <= limit
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures out == (stored == requested)))]
#[cfg_attr(flux, flux_rs::sig(fn(stored: u16, requested: u16) -> bool[stored == requested]))]
pub(crate) const fn identity(stored: u16, requested: u16) -> bool {
    stored == requested
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures out == (attempt < cap)))]
#[cfg_attr(flux, flux_rs::sig(fn(attempt: u16, cap: u16) -> bool[attempt < cap]))]
pub(crate) const fn another(attempt: u16, cap: u16) -> bool {
    attempt < cap
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures out == (!needs_clean || clean)))]
pub(crate) const fn permits(needs_clean: bool, clean: bool) -> bool {
    !needs_clean || clean
}
