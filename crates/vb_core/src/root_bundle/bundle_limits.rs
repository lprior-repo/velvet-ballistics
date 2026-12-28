#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (saved == declared && declared > 0),
))]
#[cfg_attr(flux, flux_rs::sig(fn(saved: u64, declared: u64) -> bool[saved == declared && declared > 0]))]
pub(super) const fn bound_to(saved: u64, declared: u64) -> bool {
    saved != 0 && saved == declared
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out <= workflow && out <= hard && (out == workflow || out == hard),
))]
#[cfg_attr(flux, flux_rs::sig(fn(workflow: u64, hard: u64) -> u64{v: v <= workflow && v <= hard && (v == workflow || v == hard)}))]
pub(super) const fn blob_cap(workflow: u64, hard: u64) -> u64 {
    if workflow < hard { workflow } else { hard }
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == !(used > ceiling),
))]
#[cfg_attr(flux, flux_rs::sig(fn(used: u64, ceiling: u64) -> bool[used <= ceiling]))]
pub(super) const fn admits(used: u64, ceiling: u64) -> bool {
    used <= ceiling
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (position + 1 <= boundary),
))]
#[cfg_attr(flux, flux_rs::sig(fn(position: usize, boundary: usize) -> bool[position < boundary]))]
pub(super) const fn before(position: usize, boundary: usize) -> bool {
    position < boundary
}
