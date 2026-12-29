#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RestoreDecision {
    NoCheckpoint,
    RejectRetry,
    Restore,
}

/// Selects the only legal restore path before validation and hydration.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (if !has_checkpoint {
        RestoreDecision::NoCheckpoint
    } else if is_retry {
        RestoreDecision::RejectRetry
    } else {
        RestoreDecision::Restore
    }),
))]
pub(crate) const fn decide(has_checkpoint: bool, is_retry: bool) -> RestoreDecision {
    if !has_checkpoint {
        RestoreDecision::NoCheckpoint
    } else if is_retry {
        RestoreDecision::RejectRetry
    } else {
        RestoreDecision::Restore
    }
}
