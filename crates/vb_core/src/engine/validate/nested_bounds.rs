#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures out == (index < count && index != join)))]
#[cfg_attr(flux, flux_rs::sig(fn(index: usize, join: usize, count: usize) -> bool[index < count && index != join]))]
pub(crate) const fn eligible(index: usize, join: usize, count: usize) -> bool {
    index < count && index != join
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures out == (starts >= 2)))]
#[cfg_attr(flux, flux_rs::sig(fn(starts: usize) -> bool[starts >= 2]))]
pub(crate) const fn possible(starts: usize) -> bool {
    starts >= 2
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures out == (entry < count && join < count)))]
#[cfg_attr(flux, flux_rs::sig(fn(entry: usize, join: usize, count: usize) -> bool[entry < count && join < count]))]
pub(crate) const fn endpoints(entry: usize, join: usize, count: usize) -> bool {
    entry < count && join < count
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures out == (step != outer && start)))]
#[cfg_attr(flux, flux_rs::sig(fn(step: u16, outer: u16, start: bool) -> bool[step != outer && start]))]
pub(crate) const fn inner(step: u16, outer: u16, start: bool) -> bool {
    step != outer && start
}
