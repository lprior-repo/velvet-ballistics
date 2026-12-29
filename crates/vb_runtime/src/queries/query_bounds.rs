#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

/// The largest page a query response may carry.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
pub const MAX_SET_ASIDE_PAGE: u32 = 256;

/// Clamp a client supplied page size to the response bound.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (if limit > MAX_SET_ASIDE_PAGE { MAX_SET_ASIDE_PAGE } else { limit }),
))]
pub const fn clamp_set_aside_limit(limit: u32) -> u32 {
    if limit > MAX_SET_ASIDE_PAGE {
        MAX_SET_ASIDE_PAGE
    } else {
        limit
    }
}
