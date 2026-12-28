#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures out == (entry < count)))]
#[cfg_attr(flux, flux_rs::sig(fn(entry: usize, count: usize) -> bool[entry < count]))]
pub(super) const fn in_range(entry: usize, count: usize) -> bool {
    entry < count
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures out == (count >= 2 || (count == 1 && repeated))))]
#[cfg_attr(flux, flux_rs::sig(fn(count: usize, repeated: bool) -> bool[count >= 2 || (count == 1 && repeated)]))]
pub(super) const fn compose_gathers(count: usize, repeated: bool) -> bool {
    count > 0 && (repeated || count > 1)
}
