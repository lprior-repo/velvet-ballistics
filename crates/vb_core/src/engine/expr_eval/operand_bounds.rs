#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures out == (capacity <= maximum)))]
#[cfg_attr(flux, flux_rs::sig(fn(capacity: usize, maximum: usize) -> bool[capacity <= maximum]))]
pub(crate) const fn fits(capacity: usize, maximum: usize) -> bool {
    capacity <= maximum
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures out == (len < capacity)))]
#[cfg_attr(flux, flux_rs::sig(fn(len: u8, capacity: u8) -> bool[len < capacity]))]
pub(crate) const fn room(len: u8, capacity: u8) -> bool {
    len < capacity
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures out == (len == 0)))]
#[cfg_attr(flux, flux_rs::sig(fn(len: usize) -> bool[len == 0]))]
pub(crate) const fn empty(len: usize) -> bool {
    len == 0
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures out == (actual == key)))]
#[cfg_attr(flux, flux_rs::sig(fn(actual: u32, key: u32) -> bool[actual == key]))]
pub(crate) const fn same_key(actual: u32, key: u32) -> bool {
    actual == key
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (if len == 0 { None } else { Some((len - 1) as u8) }),
))]
pub(super) const fn top(len: u8) -> Option<u8> {
    len.checked_sub(1)
}
