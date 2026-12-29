#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

/// A missing aggregate budget is valid only when no aggregate capacity was set.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == !has_capacity,
))]
pub(crate) const fn handle_missing_budget(has_capacity: bool) -> bool {
    !has_capacity
}
