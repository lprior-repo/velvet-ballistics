#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

/// Whether a table or queue may be built with this many places.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (0 < places && places <= most),
))]
#[cfg_attr(flux, flux_rs::sig(fn(places: usize, most: usize) -> bool[0 < places && places <= most]))]
pub(crate) const fn is_usable(places: usize, most: usize) -> bool {
    places > 0 && places <= most
}

/// Whether a tick with this many steps does anything.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures out == (steps > 0)))]
#[cfg_attr(flux, flux_rs::sig(fn(steps: u64) -> bool[0 < steps]))]
pub(crate) const fn moves_on(steps: u64) -> bool {
    steps > 0
}
