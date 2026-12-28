#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out <= count, out <= slots, out == count || out == slots,
))]
#[cfg_attr(flux, flux_rs::sig(fn(count: u64, slots: u64) -> u64{v: v <= count && v <= slots && (v == count || v == slots)}))]
pub(super) const fn width(count: u64, slots: u64) -> u64 {
    if count < slots { count } else { slots }
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out > 0, out >= count, out == count || out == 1,
))]
#[cfg_attr(flux, flux_rs::sig(fn(count: u64) -> u64{v: v > 0 && v >= count && (v == count || v == 1)}))]
pub(super) const fn passes(count: u64) -> u64 {
    if count == 0 { 1 } else { count }
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures out == (parent && count > 0)))]
#[cfg_attr(flux, flux_rs::sig(fn(parent: bool, count: u64) -> bool[parent && count > 0]))]
pub(super) const fn active(parent: bool, count: u64) -> bool {
    parent && count != 0
}
