#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(ok => ensures
    ok == ((executed, active, limit) == (saved, saved_active, saved_limit)),
))]
pub(super) const fn same_charge(
    executed: u64,
    active: u16,
    limit: u16,
    saved: u64,
    saved_active: u16,
    saved_limit: u16,
) -> bool {
    executed == saved && active == saved_active && limit == saved_limit
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(release => ensures
    release == (start as int + 1 <= failed <= join && (handler <= start || handler > join)),
))]
pub(super) const fn exits_group(start: u16, join: u16, failed: u16, handler: u16) -> bool {
    start < failed && failed <= join && !(start < handler && handler <= join)
}
