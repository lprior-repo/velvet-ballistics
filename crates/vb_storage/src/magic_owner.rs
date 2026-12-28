#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (owner == Some(magic)),
))]
pub(crate) const fn accepts(owner: Option<u32>, magic: u32) -> bool {
    match owner {
        Some(expected) => expected == magic,
        None => false,
    }
}
