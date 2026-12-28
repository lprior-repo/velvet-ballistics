#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures out == (target < count)))]
#[cfg_attr(flux, flux_rs::sig(fn(target: u16, count: u16) -> bool[target < count]))]
pub(crate) const fn valid(target: u16, count: u16) -> bool {
    target < count
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures out == (branch > 0)))]
#[cfg_attr(flux, flux_rs::sig(fn(branch: u16) -> bool[branch > 0]))]
pub(crate) const fn has_previous(branch: u16) -> bool {
    branch != 0
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures out == (list && output != accumulator)))]
#[cfg_attr(flux, flux_rs::sig(fn(list: bool, output: u16, accumulator: u16) -> bool[list && output != accumulator]))]
pub(crate) const fn append_last(list: bool, output: u16, accumulator: u16) -> bool {
    list && output != accumulator
}
