#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct AwaitingScheduleDecision {
    pub(crate) deadline: bool,
    pub(crate) boundary: bool,
    pub(crate) timer: bool,
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures out == !fenced))]
pub(crate) const fn require_unfenced(fenced: bool) -> bool {
    !fenced
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out.deadline == register_timer,
    out.boundary == ask,
    out.timer == register_timer,
))]
pub(crate) const fn prepare_awaiting_schedule(
    register_timer: bool,
    ask: bool,
) -> AwaitingScheduleDecision {
    AwaitingScheduleDecision {
        deadline: register_timer,
        boundary: ask,
        timer: register_timer,
    }
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures out == sequence.is_some()))]
pub(crate) const fn record_timer_ask_boundary(sequence: Option<u64>) -> bool {
    sequence.is_some()
}
