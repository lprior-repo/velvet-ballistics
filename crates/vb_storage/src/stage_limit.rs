#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures out == (attempted <= limit)))]
#[cfg_attr(flux, flux_rs::sig(fn(attempted: u64, limit: u64) -> bool[attempted <= limit]))]
pub(crate) const fn within(attempted: u64, limit: u64) -> bool {
    attempted <= limit
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (if current + extra <= u64::MAX { Some((current + extra) as u64) } else { None }),
))]
pub(crate) const fn accumulate(current: u64, extra: u64) -> Option<u64> {
    current.checked_add(extra)
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (if aborted { 0 } else { staged }),
))]
pub(crate) const fn visible(aborted: bool, staged: usize) -> usize {
    if aborted { 0 } else { staged }
}
