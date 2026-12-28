#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (repeated && (secret || derived)),
))]
pub(super) const fn derive(repeated: bool, secret: bool, derived: bool) -> bool {
    repeated && (secret || derived)
}
