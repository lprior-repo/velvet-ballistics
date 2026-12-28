#![forbid(unsafe_code)]

use core::cmp::Ordering;
#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

/// Whether a deadline has come, given how it compares with the clock.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == !(deadline_to_now is Greater),
))]
pub(crate) const fn is_due(deadline_to_now: Ordering) -> bool {
    !matches!(deadline_to_now, Ordering::Greater)
}

/// Whether a delivery may act: it must speak for the timer that is armed now,
/// and that timer's own deadline must have come.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (for_armed_timer && !(deadline_to_now is Greater)),
))]
pub(crate) const fn may_act(for_armed_timer: bool, deadline_to_now: Ordering) -> bool {
    for_armed_timer && is_due(deadline_to_now)
}
