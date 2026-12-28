#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    first <= out, next <= out, out == first || out == next,
))]
#[cfg_attr(flux, flux_rs::sig(fn(first: u64, next: u64) -> u64{v: first <= v && next <= v && (v == first || v == next)}))]
pub(super) const fn peak(first: u64, next: u64) -> u64 {
    if first >= next { first } else { next }
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    first <= out, next <= out, out == first || out == next,
))]
#[cfg_attr(flux, flux_rs::sig(fn(first: u16, next: u16) -> u16{v: first <= v && next <= v && (v == first || v == next)}))]
pub(super) const fn shape(first: u16, next: u16) -> u16 {
    if next > first { next } else { first }
}
