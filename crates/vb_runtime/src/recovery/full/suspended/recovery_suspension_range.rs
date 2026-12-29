#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == !(seq < first || seq > last),
))]
pub(super) const fn contains(first: u64, seq: u64, last: u64) -> bool {
    first <= seq && seq <= last
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (started && !scheduled && untimed && (waiting || running)),
))]
pub(super) const fn open_event(
    running: bool,
    waiting: bool,
    untimed: bool,
    scheduled: bool,
    started: bool,
) -> bool {
    (running || waiting) && untimed && !scheduled && started
}

/// The caller has found a node and a schedule for this step.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (in_range && successor && (timed_event || until) && step == pc),
))]
pub(super) const fn timer(
    pc: u16,
    step: u16,
    until: bool,
    timed_event: bool,
    successor: bool,
    in_range: bool,
) -> bool {
    pc == step && (until || timed_event) && successor && in_range
}
