#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (source + 1 <= target),
))]
#[cfg_attr(flux, flux_rs::sig(fn(source: usize, target: usize) -> bool[source < target]))]
pub(super) const fn advances(source: usize, target: usize) -> bool {
    target > source
}
