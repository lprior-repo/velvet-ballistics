#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures out == (outer == nested)))]
pub(crate) const fn matches_owner(outer: u64, nested: u64) -> bool {
    outer == nested
}
