#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

/// A submitted budget cannot begin in the future.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (origin as int <= now as int),
))]
#[cfg_attr(flux, flux_rs::sig(fn(origin: u64, now: u64) -> bool[origin <= now]))]
pub(super) const fn has_started(origin: u64, now: u64) -> bool {
    origin <= now
}
