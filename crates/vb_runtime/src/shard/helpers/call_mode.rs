#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

/// What a run may do with the outside call that it waits for.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CallMode {
    /// Make it.
    Make,
    /// Only look up whether it was made.
    LookUp,
}

/// The mode after a restart. The call that waits then may have been made
/// before, so it is only looked up until it settles. A failure that a worker
/// reports settles it: a try that starts behind a later restart is made.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out is LookUp <==> a_call_waits,
))]
pub(crate) const fn after_restart(a_call_waits: bool) -> CallMode {
    if a_call_waits {
        CallMode::LookUp
    } else {
        CallMode::Make
    }
}

/// The mode after a call settled: the next one is new. A failed call that is
/// tried again has not settled.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (if tried_again { mode } else { CallMode::Make }),
))]
pub(crate) const fn after_settled(mode: CallMode, tried_again: bool) -> CallMode {
    if tried_again { mode } else { CallMode::Make }
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures out == (mode is Make)))]
pub(crate) const fn may_make(mode: CallMode) -> bool {
    matches!(mode, CallMode::Make)
}

/// A registered effect needs one free command slot for its receipt.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures out == (remaining != 0)))]
pub(crate) const fn completion_fits(remaining: usize) -> bool {
    remaining > 0
}
