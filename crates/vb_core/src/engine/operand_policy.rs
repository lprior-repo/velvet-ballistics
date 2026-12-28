#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures out == (index < count)))]
#[cfg_attr(flux, flux_rs::sig(fn(index: usize, count: usize) -> bool[index < count]))]
pub(crate) const fn remaining(index: usize, count: usize) -> bool {
    index < count
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures out == (integer || float)))]
pub(crate) const fn numeric(integer: bool, float: bool) -> bool {
    integer || float
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures out == (!boolean)))]
pub(crate) const fn prompt(boolean: bool) -> bool {
    !boolean
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (if take { Some(target) } else { None }),
))]
pub(super) const fn selected(take: bool, target: u16) -> Option<u16> {
    if take { Some(target) } else { None }
}
