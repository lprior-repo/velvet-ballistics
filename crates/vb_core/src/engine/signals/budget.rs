#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (if requested <= limit { requested } else { limit }),
))]
#[cfg_attr(flux, flux_rs::sig(fn(requested: u64, limit: u64) -> u64{v: v <= limit && v <= requested && (v == requested || v == limit)}))]
pub(super) const fn capped(requested: u64, limit: u64) -> u64 {
    if requested > limit { limit } else { requested }
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (if *old(remaining) > limit { None } else { Some(*old(remaining) != 0) }),
    *final(remaining) == (if 0 < *old(remaining) <= limit { *old(remaining) - 1 } else { *old(remaining) as int }),
))]
pub(super) fn take(remaining: &mut u64, limit: u64) -> Option<bool> {
    if *remaining > limit {
        return None;
    }
    if *remaining == 0 {
        return Some(false);
    }
    *remaining = remaining.saturating_sub(1);
    Some(true)
}

// Charge work inside the step that was just taken. The run goes on in a later
// turn, so an estimate that is too high costs time and never a result.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (if extra <= remaining { remaining - extra } else { 0 }),
))]
pub(super) const fn after_work(remaining: u64, extra: u64) -> u64 {
    remaining.saturating_sub(extra)
}
