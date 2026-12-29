#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
#[derive(Clone, Copy)]
pub(super) enum Remaining {
    None,
    CapacityMismatch,
    Retry,
}

/// A malformed capacity matters only for this action's immediate policy,
/// but must be rejected even when the recorded attempt cannot advance.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    (out is CapacityMismatch) == (delay == 0 && action == Some(failed) && capacity != limit),
    (out is Retry) == (delay == 0 && action == Some(failed) && capacity == limit && advances),
    (out is None) == (delay != 0 || action != Some(failed) || (capacity == limit && !advances)),
))]
pub(super) fn immediate_left(
    delay: u64,
    action: Option<u16>,
    failed: u16,
    capacity: u16,
    limit: u16,
    advances: bool,
) -> Remaining {
    if delay != 0 || action != Some(failed) {
        Remaining::None
    } else if capacity != limit {
        Remaining::CapacityMismatch
    } else if advances {
        Remaining::Retry
    } else {
        Remaining::None
    }
}
