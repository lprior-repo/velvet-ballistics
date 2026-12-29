#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

/// Only the pause kind and the workflow step participate in this lookup.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
#[derive(Clone, Copy)]
pub(super) enum Pause {
    OpenAsk(u16),
    OpenWaitEvent(u16),
    WaitingTimer(u16),
    TimedAsk(u16),
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (actual == Some(requested)),
))]
pub(super) fn matches_step(actual: Option<Pause>, requested: Pause) -> bool {
    match (actual, requested) {
        (Some(Pause::OpenAsk(a)), Pause::OpenAsk(b))
        | (Some(Pause::OpenWaitEvent(a)), Pause::OpenWaitEvent(b))
        | (Some(Pause::WaitingTimer(a)), Pause::WaitingTimer(b))
        | (Some(Pause::TimedAsk(a)), Pause::TimedAsk(b)) => a == b,
        _ => false,
    }
}
