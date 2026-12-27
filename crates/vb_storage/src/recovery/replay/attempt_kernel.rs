#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

/// The run attempt of a row. A row without one belongs to the first attempt.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (match attempt { Some(n) => n, None => 1 }),
))]
pub(super) const fn or_first(attempt: Option<u16>) -> u16 {
    match attempt {
        Some(attempt) => attempt,
        None => 1,
    }
}

/// Whether a row of `attempt` lost its effect because the run went on to `newest`.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == ((match attempt { Some(n) => n, None => 1 }) < newest),
))]
pub(super) const fn is_stale(attempt: Option<u16>, newest: u16) -> bool {
    or_first(attempt) < newest
}

/// Whether a run without a plan went back to an earlier step.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (previous matches Some(step) && current < step),
))]
pub(super) const fn steps_back(previous: Option<u16>, current: u16) -> bool {
    match previous {
        Some(step) => current < step,
        None => false,
    }
}
