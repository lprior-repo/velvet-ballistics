#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

/// A decoded event or snapshot key cannot confer authority over another run.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures out == (owner == run)))]
#[cfg_attr(flux, flux_rs::sig(fn(owner: u64, run: u64) -> bool[owner == run]))]
pub(crate) const fn owns_key(owner: u64, run: u64) -> bool {
    owner == run
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures out == (seq < cutoff)))]
#[cfg_attr(flux, flux_rs::sig(fn(seq: u64, cutoff: u64) -> bool[seq < cutoff]))]
const fn before_snapshot(seq: u64, cutoff: u64) -> bool {
    seq < cutoff
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out as int == if seq < cutoff && count < u64::MAX { count + 1 } else { count as int },
))]
pub(crate) const fn count_event(count: u64, seq: u64, cutoff: u64) -> u64 {
    if before_snapshot(seq, cutoff) {
        count.saturating_add(1)
    } else {
        count
    }
}
