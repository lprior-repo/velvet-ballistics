#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures out == (recorded == expected)))]
pub(super) const fn same_run(recorded: u64, expected: u64) -> bool {
    recorded == expected
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures out == (recorded == expected)))]
#[cfg_attr(flux, flux_rs::sig(fn(recorded: u16, expected: u16) -> bool[recorded == expected]))]
pub(super) const fn same_slot(recorded: u16, expected: u16) -> bool {
    recorded == expected
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures out == (current == observed)))]
#[cfg_attr(flux, flux_rs::sig(fn(current: u32, observed: u32) -> bool[current == observed]))]
pub(super) const fn same_page(current: u32, observed: u32) -> bool {
    current == observed
}
