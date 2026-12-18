#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (if actual <= limit { Ok(()) } else { Err((actual, limit)) }),
))]
pub(super) const fn check(actual: usize, limit: usize) -> Result<(), (usize, usize)> {
    if actual > limit {
        Err((actual, limit))
    } else {
        Ok(())
    }
}
