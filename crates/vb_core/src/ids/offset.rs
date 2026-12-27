#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

/// The index `by` places after `index`, or nothing when no index is that large.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (if index + by <= u16::MAX { Some((index + by) as u16) } else { None }),
))]
pub(super) const fn forward(index: u16, by: u16) -> Option<u16> {
    index.checked_add(by)
}
