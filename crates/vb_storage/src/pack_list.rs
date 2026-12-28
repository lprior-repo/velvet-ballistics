#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures out == (0 < count <= maximum)))]
#[cfg_attr(flux, flux_rs::sig(fn(count: usize, maximum: usize) -> bool[count > 0 && count <= maximum]))]
pub(crate) const fn populated(count: usize, maximum: usize) -> bool {
    count != 0 && count <= maximum
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures out == (previous < next)))]
#[cfg_attr(flux, flux_rs::sig(fn(previous: u16, next: u16) -> bool[previous < next]))]
pub(crate) const fn ordered(previous: u16, next: u16) -> bool {
    previous < next
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures out == (count == expected)))]
#[cfg_attr(flux, flux_rs::sig(fn(count: usize, expected: usize) -> bool[count == expected]))]
pub(crate) const fn complete(count: usize, expected: usize) -> bool {
    count == expected
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures out == (policy && count <= maximum && digest)))]
#[cfg_attr(flux, flux_rs::sig(fn(policy: bool, count: usize, maximum: usize, digest: bool) -> bool[policy && count <= maximum && digest]))]
pub(crate) const fn envelope(policy: bool, count: usize, maximum: usize, digest: bool) -> bool {
    policy && count <= maximum && digest
}
