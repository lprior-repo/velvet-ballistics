#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
pub(super) enum Child {
    Descend,
    RejectCycle,
    Reuse,
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    matches!(out, Child::Reuse) == complete,
    matches!(out, Child::RejectCycle) == (!complete && active),
    matches!(out, Child::Descend) == (!complete && !active),
))]
pub(super) const fn classify(complete: bool, active: bool) -> Child {
    if complete {
        Child::Reuse
    } else if active {
        Child::RejectCycle
    } else {
        Child::Descend
    }
}
