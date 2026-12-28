#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == !(count > capacity),
))]
#[cfg_attr(flux, flux_rs::sig(fn(count: usize, capacity: usize) -> bool[count <= capacity]))]
pub(super) const fn accommodates(count: usize, capacity: usize) -> bool {
    count <= capacity
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (declared == measured),
))]
#[cfg_attr(flux, flux_rs::sig(fn(declared: u32, measured: u32) -> bool[declared == measured]))]
pub(super) const fn consistent(declared: u32, measured: u32) -> bool {
    declared == measured
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (previous + 1 <= alias),
))]
#[cfg_attr(flux, flux_rs::sig(fn(previous: u32, alias: u32) -> bool[previous < alias]))]
pub(super) const fn ordered(previous: u32, alias: u32) -> bool {
    previous < alias
}
