#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(closed => ensures
    !closed == (!was_closed && header),
))]
pub(super) fn after_row(was_closed: bool, header: bool) -> bool {
    was_closed || !header
}
