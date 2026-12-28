#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

/// Zero is reserved in every run-bearing storage key.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures out == (run > 0)))]
#[cfg_attr(flux, flux_rs::sig(fn(run: u64) -> bool[run > 0]))]
pub(super) const fn usable_run(run: u64) -> bool {
    run != 0
}
