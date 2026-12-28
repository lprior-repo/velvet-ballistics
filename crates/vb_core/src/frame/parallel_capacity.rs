#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

/// What a run gets that asks for more lanes.
#[derive(Clone, Copy)]
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
pub(super) enum Room {
    /// All of them. This many are in flight then.
    Lanes(u16),
    OverLimit,
    Overflow,
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures out == (requested <= limit)))]
#[cfg_attr(flux, flux_rs::sig(fn(requested: u16, limit: u16) -> bool[requested <= limit]))]
pub(super) const fn within_limit(requested: u16, limit: u16) -> bool {
    requested <= limit
}

/// A Together block starts all of its branches or none of them.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (if in_flight + branches > u16::MAX {
        Room::Overflow
    } else if in_flight + branches > limit {
        Room::OverLimit
    } else {
        Room::Lanes((in_flight + branches) as u16)
    }),
))]
pub(super) const fn enter(in_flight: u16, branches: u16, limit: u16) -> Room {
    match in_flight.checked_add(branches) {
        None => Room::Overflow,
        Some(lanes) => {
            if within_limit(lanes, limit) {
                Room::Lanes(lanes)
            } else {
                Room::OverLimit
            }
        }
    }
}

/// The lanes in flight after a block joined, or nothing when it had more lanes
/// than the run.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (if branches <= in_flight { Some((in_flight - branches) as u16) } else { None }),
))]
pub(super) const fn leave(in_flight: u16, branches: u16) -> Option<u16> {
    in_flight.checked_sub(branches)
}
