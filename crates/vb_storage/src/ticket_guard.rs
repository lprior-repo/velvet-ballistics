#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (run_attempt > 0 && 0 < attempt <= capacity),
))]
#[cfg_attr(flux, flux_rs::sig(fn(run_attempt: u16, attempt: u16, capacity: u16) -> bool[run_attempt > 0 && attempt > 0 && attempt <= capacity]))]
pub(crate) const fn in_capacity(run_attempt: u16, attempt: u16, capacity: u16) -> bool {
    run_attempt != 0 && attempt != 0 && attempt <= capacity
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (next == expected && next <= capacity <= maximum),
))]
#[cfg_attr(flux, flux_rs::sig(fn(expected: u16, next: u16, capacity: u16, maximum: u16) -> bool[next == expected && next <= capacity && capacity <= maximum]))]
const fn next_fits(expected: u16, next: u16, capacity: u16, maximum: u16) -> bool {
    next == expected && next <= capacity && capacity <= maximum
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (next == attempt + 1 && next <= capacity <= maximum),
))]
pub(crate) const fn successor(attempt: u16, next: u16, capacity: u16, maximum: u16) -> bool {
    match attempt.checked_add(1) {
        Some(expected) => next_fits(expected, next, capacity, maximum),
        None => false,
    }
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures out == (0 < delay <= maximum)))]
#[cfg_attr(flux, flux_rs::sig(fn(delay: u64, maximum: u64) -> bool[delay > 0 && delay <= maximum]))]
const fn delay_fits(delay: u64, maximum: u64) -> bool {
    delay != 0 && delay <= maximum
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (scheduled < deadline <= scheduled + maximum),
))]
pub(crate) const fn timely(scheduled: u64, deadline: u64, maximum: u64) -> bool {
    match deadline.checked_sub(scheduled) {
        Some(delay) => delay_fits(delay, maximum),
        None => false,
    }
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (version && generation && owner && size && key && digest),
))]
pub(crate) const fn attested(
    version: bool,
    generation: bool,
    owner: bool,
    size: bool,
    key: bool,
    digest: bool,
) -> bool {
    version && generation && owner && size && key && digest
}
