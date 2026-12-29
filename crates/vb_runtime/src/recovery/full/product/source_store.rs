#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(seed => ensures
    seed == (!has_store && !retry),
))]
pub(super) fn needs_source(has_store: bool, retry: bool) -> bool {
    !has_store && !retry
}
