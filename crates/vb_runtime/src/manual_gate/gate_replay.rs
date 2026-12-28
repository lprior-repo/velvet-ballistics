#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures out == (requester && time && sequence)))]
pub(super) const fn opening(requester: bool, time: bool, sequence: bool) -> bool {
    sequence && requester && time
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures out == (!approving || !required || !same)))]
pub(super) const fn separated(approving: bool, required: bool, same: bool) -> bool {
    !(approving && required && same)
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures out == (escalation || matches)))]
pub(super) const fn delegated(escalation: bool, matches: bool) -> bool {
    matches || escalation
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures out == (!same)))]
pub(super) const fn distinct(same: bool) -> bool {
    !same
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures out == (approved || denied || escalated)))]
pub(super) const fn terminal(approved: bool, denied: bool, escalated: bool) -> bool {
    approved || denied || escalated
}
