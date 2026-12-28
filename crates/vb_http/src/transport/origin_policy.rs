#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

/// No redirect or retry may change either part of the pinned origin.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    !out == (!same_authority || !same_scheme),
))]
pub(crate) const fn permits(same_authority: bool, same_scheme: bool) -> bool {
    same_authority && same_scheme
}
