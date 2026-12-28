#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
pub(crate) enum Mode {
    Immediate,
    Retry,
    Wait,
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    (out == Mode::Immediate) == ready,
    (out == Mode::Wait) == (!ready && !deferred),
))]
pub(crate) const fn mode(ready: bool, deferred: bool) -> Mode {
    if ready {
        Mode::Immediate
    } else if deferred {
        Mode::Retry
    } else {
        Mode::Wait
    }
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures out == (next < current)))]
#[cfg_attr(flux, flux_rs::sig(fn(next: u128, current: u128) -> bool[next < current]))]
const fn earlier(next: u128, current: u128) -> bool {
    next < current
}

/// Choose an existing Duration, comparing its exact nanoseconds without narrowing.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (current is None || next < current->0),
))]
pub(crate) const fn replace(current: Option<u128>, next: u128) -> bool {
    match current {
        Some(n) => earlier(next, n),
        None => true,
    }
}
