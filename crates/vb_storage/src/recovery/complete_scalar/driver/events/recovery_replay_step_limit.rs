#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

// The charge has already happened. A row at the limit is still admissible.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(ok => ensures
    ok == (executed as int <= maximum as int),
))]
pub(super) const fn within(executed: u64, maximum: u64) -> bool {
    executed <= maximum
}
