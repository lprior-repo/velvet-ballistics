#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
pub(super) enum Deadline {
    At {
        limit_millis: u64,
        deadline: u64,
    },
    LimitTooLarge,
    /// The limit fits, but not after this start. The value is the limit.
    TooLate(u64),
}

/// The moment a run that started at `started` must be over, in milliseconds.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (if seconds * 1_000 > u64::MAX { Deadline::LimitTooLarge }
        else if started + seconds * 1_000 > u64::MAX { Deadline::TooLate((seconds * 1_000) as u64) }
        else { Deadline::At {
            limit_millis: (seconds * 1_000) as u64, deadline: (started + seconds * 1_000) as u64 } }),
))]
pub(super) const fn deadline(started: u64, seconds: u64) -> Deadline {
    match seconds.checked_mul(1_000) {
        Some(limit_millis) => match started.checked_add(limit_millis) {
            Some(deadline) => Deadline::At {
                limit_millis,
                deadline,
            },
            None => Deadline::TooLate(limit_millis),
        },
        None => Deadline::LimitTooLarge,
    }
}

/// The deadline itself is still in time.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures out == (now > deadline)))]
#[cfg_attr(flux, flux_rs::sig(fn(now: u64, deadline: u64) -> bool[now > deadline]))]
pub(super) const fn is_over(now: u64, deadline: u64) -> bool {
    now > deadline
}
