#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

/// What one journaled step does to the count of branches in flight.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
pub(super) enum Lanes {
    Keep,
    Open(u16),
    Close(u16),
}

/// The branches in flight after a step, or nothing when the history closes more
/// than it opened or opens more than a frame can hold.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == match lanes {
        Lanes::Keep => Some(current),
        Lanes::Open(count) => if current + count <= u16::MAX { Some((current + count) as u16) } else { None },
        Lanes::Close(count) => if count <= current { Some((current - count) as u16) } else { None },
    },
))]
pub(super) const fn after(current: u16, lanes: Lanes) -> Option<u16> {
    match lanes {
        Lanes::Keep => Some(current),
        Lanes::Open(count) => current.checked_add(count),
        Lanes::Close(count) => current.checked_sub(count),
    }
}
