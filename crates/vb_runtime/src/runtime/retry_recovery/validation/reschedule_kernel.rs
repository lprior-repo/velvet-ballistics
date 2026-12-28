#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

/// What a ticket carries on to the next attempt.
#[derive(Clone, Copy)]
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
pub(super) struct Authority {
    pub(super) attempt: u16,
    pub(super) capacity: u16,
    pub(super) key: u128,
}

/// The row schedules an action of this step. `scheduled`: the step that the
/// row schedules, if it schedules one.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (scheduled == Some(step)),
))]
pub(super) const fn schedules(scheduled: Option<u16>, step: u16) -> bool {
    match scheduled {
        Some(scheduled) => scheduled == step,
        None => false,
    }
}

/// The next ticket takes the attempt that the timer granted and changes
/// neither the number of attempts nor the key that the action is known by.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (next.attempt == granted && next.capacity == failed.capacity && next.key == failed.key),
))]
pub(super) const fn carries_on(failed: Authority, next: Authority, granted: u16) -> bool {
    next.attempt == granted && next.capacity == failed.capacity && next.key == failed.key
}
