#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures out == (size <= limit)))]
#[cfg_attr(flux, flux_rs::sig(fn(size: u32, limit: u32) -> bool[size <= limit]))]
pub(crate) const fn payload(size: u32, limit: u32) -> bool {
    size <= limit
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures out == (slots > 0)))]
#[cfg_attr(flux, flux_rs::sig(fn(slots: u16) -> bool[slots > 0]))]
pub(crate) const fn declared(slots: u16) -> bool {
    slots != 0
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures out == (index < count)))]
#[cfg_attr(flux, flux_rs::sig(fn(index: u16, count: u16) -> bool[index < count]))]
pub(crate) const fn addressable(index: u16, count: u16) -> bool {
    index < count
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures out == (size == claim)))]
#[cfg_attr(flux, flux_rs::sig(fn(size: u32, claim: u32) -> bool[size == claim]))]
pub(crate) const fn reported(size: u32, claim: u32) -> bool {
    size == claim
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures out == (used < maximum)))]
#[cfg_attr(flux, flux_rs::sig(fn(used: u64, maximum: u64) -> bool[used < maximum]))]
pub(crate) const fn incrementable(used: u64, maximum: u64) -> bool {
    used < maximum
}
