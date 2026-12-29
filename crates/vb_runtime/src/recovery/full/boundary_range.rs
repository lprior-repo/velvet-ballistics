#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

/// Range evidence may add a refusal, never erase a prior one. Missing evidence
/// carries no sequence claim; matching the recovered step is a separate check.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    !out == (!prior && match row {
        Some(seq) => first <= seq && seq <= last,
        None => true,
    }),
))]
pub(super) const fn blocked(prior: bool, row: Option<u64>, first: u64, last: u64) -> bool {
    match row {
        Some(seq) => prior || seq < first || seq > last,
        None => prior,
    }
}
