#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out >= high && out >= depth && (out == high || out == depth),
))]
#[cfg_attr(flux, flux_rs::sig(fn(high: u8, depth: u8) -> u8{v: v >= high && v >= depth && (v == high || v == depth)}))]
pub(super) const fn observe(high: u8, depth: u8) -> u8 {
    if high < depth { depth } else { high }
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (required == declared),
))]
#[cfg_attr(flux, flux_rs::sig(fn(required: u8, declared: u8) -> bool[required == declared]))]
pub(super) const fn exact(required: u8, declared: u8) -> bool {
    required == declared
}
