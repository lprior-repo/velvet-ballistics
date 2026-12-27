#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
pub(super) enum Moment {
    /// The deadline does not fit the clock.
    NoDeadline,
    BeforeOpen,
    InTime,
    /// Too late; the value is the deadline.
    Late(u64),
}

/// Where a time stands to a gate that opened at `opened` and waits `timeout`.
/// The deadline itself is still in time.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (if opened + timeout > u64::MAX { Moment::NoDeadline }
        else if at < opened { Moment::BeforeOpen }
        else if at > opened + timeout { Moment::Late((opened + timeout) as u64) }
        else { Moment::InTime }),
))]
pub(super) const fn moment(opened: u64, timeout: u64, at: u64) -> Moment {
    match opened.checked_add(timeout) {
        None => Moment::NoDeadline,
        Some(_) if at < opened => Moment::BeforeOpen,
        Some(deadline) if at > deadline => Moment::Late(deadline),
        Some(_) => Moment::InTime,
    }
}
