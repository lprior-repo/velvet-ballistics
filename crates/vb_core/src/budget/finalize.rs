#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures out == 2_592_000,))]
pub(super) const fn default_lifetime_seconds() -> u64 {
    2_592_000
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out.0 == slots as int,
    out.1 == 2_592_000,
))]
pub(super) fn limits(slots: u16) -> (u64, u64) {
    (u64::from(slots), default_lifetime_seconds())
}
