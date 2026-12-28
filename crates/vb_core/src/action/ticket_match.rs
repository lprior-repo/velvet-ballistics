#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures out == (attempt > 0 && attempt <= capacity)))]
#[cfg_attr(flux, flux_rs::sig(fn(attempt: u16, capacity: u16) -> bool[attempt > 0 && attempt <= capacity]))]
pub(crate) const fn permitted(attempt: u16, capacity: u16) -> bool {
    attempt > 0 && attempt <= capacity
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures out == (actual == expected)))]
#[cfg_attr(flux, flux_rs::sig(fn(actual: u16, expected: u16) -> bool[actual == expected]))]
pub(crate) const fn at(actual: u16, expected: u16) -> bool {
    actual == expected
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures out == (key == step || key == legacy)))]
pub(crate) const fn valid_key(key: u128, step: u128, legacy: u128) -> bool {
    key == step || key == legacy
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures out == (a == b)))]
pub(crate) const fn same(a: Invocation, b: Invocation) -> bool {
    a.0 == b.0
        && a.1 == b.1
        && a.2 == b.2
        && a.3 == b.3
        && a.4 == b.4
        && a.5 == b.5
        && a.6 == b.6
        && a.7 == b.7
}

// Run, step, sequence, action, run attempt, attempt, key, capacity. A fence
// belongs to the delivery, not the invocation being delivered.
pub(crate) type Invocation = (u64, u16, u64, u16, u16, u16, u128, u16);
