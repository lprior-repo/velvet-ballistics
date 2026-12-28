#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures out == (count <= limit)))]
#[cfg_attr(flux, flux_rs::sig(fn(count: usize, limit: usize) -> bool[count <= limit]))]
pub(crate) const fn within(count: usize, limit: usize) -> bool {
    count <= limit
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures out == (values == markers)))]
#[cfg_attr(flux, flux_rs::sig(fn(values: usize, markers: usize) -> bool[values == markers]))]
pub(crate) const fn paired(values: usize, markers: usize) -> bool {
    values == markers
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures out == (index < size)))]
#[cfg_attr(flux, flux_rs::sig(fn(index: usize, size: usize) -> bool[index < size]))]
pub(crate) const fn exists(index: usize, size: usize) -> bool {
    index < size
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures out == (value > 0 && value <= cap)))]
#[cfg_attr(flux, flux_rs::sig(fn(value: usize, cap: usize) -> bool[value > 0 && value <= cap]))]
pub(crate) const fn budget(value: usize, cap: usize) -> bool {
    value > 0 && value <= cap
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures out == (present || clean)))]
pub(crate) const fn valid_cell(present: bool, clean: bool) -> bool {
    present || clean
}
