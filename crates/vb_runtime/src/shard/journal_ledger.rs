#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

/// A counter of a run, its journal bytes, its next sequence or the milliseconds
/// of its clock, after `by` more. It never wraps.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (if held + by <= u64::MAX { Some((held + by) as u64) } else { None }),
))]
pub(crate) const fn advance(held: u64, by: u64) -> Option<u64> {
    held.checked_add(by)
}

/// Whether `bytes` pass the run's journal budget. A run without a budget has no limit.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (budget matches Some(limit) && bytes > limit),
))]
pub(crate) const fn over_budget(bytes: u64, budget: Option<u64>) -> bool {
    match budget {
        Some(limit) => bytes > limit,
        None => false,
    }
}
