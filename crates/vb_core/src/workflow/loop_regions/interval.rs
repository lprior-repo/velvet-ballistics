#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == !(step < lo || step > hi),
))]
#[cfg_attr(flux, flux_rs::sig(fn(lo: u16, hi: u16, step: u16) -> bool[lo <= step && step <= hi]))]
pub(super) const fn covers(lo: u16, hi: u16, step: u16) -> bool {
    lo <= step && step <= hi
}

// Overlapping loops must order their endpoints in opposite directions.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (b < c || d < a || (a != c && b != d && (a < c) == (d < b))),
))]
#[cfg_attr(flux, flux_rs::sig(fn(a: u16, b: u16, c: u16, d: u16) -> bool[b < c || d < a || (a < c && d < b) || (c < a && b < d)]))]
pub(super) const fn compatible(a: u16, b: u16, c: u16, d: u16) -> bool {
    b < c || d < a || (a < c && d < b) || (c < a && b < d)
}

#[cfg(test)]
#[path = "interval_tests.rs"]
mod tests;
