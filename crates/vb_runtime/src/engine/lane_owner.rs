#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures out == (previous < candidate)))]
#[cfg_attr(flux, flux_rs::sig(fn(previous: u16, candidate: u16) -> bool[previous < candidate]))]
pub(crate) const fn prefer(previous: u16, candidate: u16) -> bool {
    previous < candidate
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures out == (end == owner)))]
#[cfg_attr(flux, flux_rs::sig(fn(end: u16, owner: u16) -> bool[end == owner]))]
pub(crate) const fn owns(end: u16, owner: u16) -> bool {
    end == owner
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures out == (done == index && entry <= step && step < next)))]
#[cfg_attr(flux, flux_rs::sig(fn(done: usize, index: usize, entry: u16, step: u16, next: u16) -> bool[done == index && entry <= step && step < next]))]
pub(crate) const fn active(done: usize, index: usize, entry: u16, step: u16, next: u16) -> bool {
    done == index && entry <= step && step < next
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures out == (expression && recoverable)))]
pub(crate) const fn ordinary(expression: bool, recoverable: bool) -> bool {
    expression && recoverable
}
