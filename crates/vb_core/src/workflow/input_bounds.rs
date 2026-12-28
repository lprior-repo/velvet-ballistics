#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == !(value < lower || value > upper),
))]
#[cfg_attr(flux, flux_rs::sig(fn(lower: i64, upper: i64, value: i64) -> bool[lower <= value && value <= upper]))]
pub(super) const fn accepts(lower: i64, upper: i64, value: i64) -> bool {
    lower <= value && value <= upper
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (lower > upper),
))]
#[cfg_attr(flux, flux_rs::sig(fn(lower: i64, upper: i64) -> bool[lower > upper]))]
pub(super) const fn empty(lower: i64, upper: i64) -> bool {
    upper < lower
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (length < 0),
))]
#[cfg_attr(flux, flux_rs::sig(fn(length: i64) -> bool[length < 0]))]
pub(super) const fn negative(length: i64) -> bool {
    length < 0
}
