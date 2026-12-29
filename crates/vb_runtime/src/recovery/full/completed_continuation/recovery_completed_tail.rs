#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Completion {
    Succeeded,
    Resolved,
    Envelope,
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Target {
    Ask,
    WaitUntil,
    WaitEvent(bool),
    Do,
    Other,
}

/// Only unconditional continuations qualify. A wait event needs a deadline slot.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (if (row == Completion::Succeeded && target == Target::Ask)
            || (row == Completion::Resolved && (target == Target::WaitUntil || target == Target::WaitEvent(true)))
            || (row == Completion::Envelope && target == Target::Do)
        { Some(step) } else { None }),
))]
#[must_use]
pub(super) fn select<T>(row: Completion, target: Target, step: T) -> Option<T> {
    match (row, target) {
        (Completion::Succeeded, Target::Ask)
        | (Completion::Resolved, Target::WaitUntil | Target::WaitEvent(true))
        | (Completion::Envelope, Target::Do) => Some(step),
        _ => None,
    }
}
