#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out.is_some() == (durable || relaxed),
    (out == Some(true)) == durable,
    (out == Some(false)) == (!durable && relaxed),
))]
pub(super) const fn required(durable: bool, relaxed: bool) -> Option<bool> {
    if durable {
        Some(true)
    } else if relaxed {
        Some(false)
    } else {
        None
    }
}
