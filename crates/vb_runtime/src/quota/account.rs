#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

/// What one more reservation does to a counted resource.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
pub(super) enum Reserve {
    Taken(u64),
    /// Refused; the value is the total that was asked for, capped at the counter.
    Over(u64),
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (if used + cost > u64::MAX { Reserve::Over(u64::MAX) }
        else if used + cost > limit { Reserve::Over((used + cost) as u64) }
        else { Reserve::Taken((used + cost) as u64) }),
))]
pub(super) const fn reserve(used: u64, cost: u64, limit: u64) -> Reserve {
    match used.checked_add(cost) {
        None => Reserve::Over(u64::MAX),
        Some(total) if total > limit => Reserve::Over(total),
        Some(total) => Reserve::Taken(total),
    }
}

/// Gives back what was reserved. Giving back more than is held is an accounting
/// error, never a zero.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (if cost <= used { Some((used - cost) as u64) } else { None }),
))]
pub(super) const fn release(used: u64, cost: u64) -> Option<u64> {
    used.checked_sub(cost)
}

/// A limit may be set only where the present use already respects it.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures out == (used <= limit)))]
#[cfg_attr(flux, flux_rs::sig(fn(used: u64, limit: u64) -> bool[used <= limit]))]
pub(super) const fn limit_holds(used: u64, limit: u64) -> bool {
    used <= limit
}
