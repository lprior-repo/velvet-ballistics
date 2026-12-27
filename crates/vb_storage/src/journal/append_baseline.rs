#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

/// The oldest row a run may still get: the rows below its snapshot, or below its
/// first kept row, are gone and must not come back.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (match first_kept {
        Some(first) => if first < snapshot { first } else { snapshot },
        None => snapshot,
    }),
))]
pub(super) const fn baseline(snapshot: u64, first_kept: Option<u64>) -> u64 {
    match first_kept {
        Some(first) if first < snapshot => first,
        _ => snapshot,
    }
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures out == (seq >= baseline)))]
#[cfg_attr(flux, flux_rs::sig(fn(seq: u64, baseline: u64) -> bool[seq >= baseline]))]
pub(super) const fn may_append(seq: u64, baseline: u64) -> bool {
    seq >= baseline
}
