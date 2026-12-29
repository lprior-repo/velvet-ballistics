#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (prior || !(first <= seq && seq <= last)),
))]
#[cfg_attr(flux, flux_rs::sig(fn(prior: bool, seq: u64, first: u64, last: u64) -> bool[prior || !(first <= seq && seq <= last)]))]
const fn blocked_at(prior: bool, seq: u64, first: u64, last: u64) -> bool {
    prior || seq < first || seq > last
}

/// Range evidence may add a refusal, never erase a prior one. Missing evidence
/// carries no sequence claim; matching the recovered step is a separate check.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    !out == (!prior && match row {
        Some(seq) => first <= seq && seq <= last,
        None => true,
    }),
))]
#[cfg_attr(flux, flux_rs::sig(fn(prior: bool, Option<u64>[@present], first: u64, last: u64)
    -> bool{b: (!prior || b) && (present || b == prior) && (!present || first <= last || b)}))]
pub(super) const fn blocked(prior: bool, row: Option<u64>, first: u64, last: u64) -> bool {
    match row {
        Some(seq) => blocked_at(prior, seq, first, last),
        None => prior,
    }
}
