#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

/// One attempt of an action, as its ticket names it.
#[derive(Clone, Copy)]
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
pub(super) struct Attempt {
    pub(super) run: u64,
    pub(super) step: u16,
    pub(super) action: u16,
    pub(super) run_attempt: u16,
    pub(super) attempt: u16,
}

/// A retry without a delay is the same action of the same step in the same run
/// attempt, one attempt later.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (next.run == failed.run
        && next.step == failed.step
        && next.action == failed.action
        && next.run_attempt == failed.run_attempt
        && next.attempt == failed.attempt + 1),
))]
pub(super) fn follows(failed: Attempt, next: Attempt) -> bool {
    next.run == failed.run
        && next.step == failed.step
        && next.action == failed.action
        && next.run_attempt == failed.run_attempt
        && failed.attempt.checked_add(1) == Some(next.attempt)
}
