#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (index + 1 <= count),
))]
#[cfg_attr(flux, flux_rs::sig(fn(index: usize, count: usize) -> bool[index < count]))]
pub(super) const fn available(index: usize, count: usize) -> bool {
    index < count
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == !(branches == 0 && !fallback),
))]
#[cfg_attr(flux, flux_rs::sig(fn(branches: usize, fallback: bool) -> bool[branches > 0 || fallback]))]
pub(super) const fn routed(branches: usize, fallback: bool) -> bool {
    branches != 0 || fallback
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (body < done || done < body),
))]
#[cfg_attr(flux, flux_rs::sig(fn(body: u16, done: u16) -> bool[body != done]))]
pub(super) const fn distinct(body: u16, done: u16) -> bool {
    body != done
}
