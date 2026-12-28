#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures out == (used <= ceiling)))]
#[cfg_attr(flux, flux_rs::sig(fn(used: usize, ceiling: usize) -> bool[used <= ceiling]))]
pub(super) const fn fits(used: usize, ceiling: usize) -> bool {
    used <= ceiling
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures out == (done < total)))]
#[cfg_attr(flux, flux_rs::sig(fn(done: usize, total: usize) -> bool[done < total]))]
pub(super) const fn pending(done: usize, total: usize) -> bool {
    done < total
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out <= a, out <= b, out == a || out == b,
))]
#[cfg_attr(flux, flux_rs::sig(fn(a: usize, b: usize) -> usize{v: v <= a && v <= b && (v == a || v == b)}))]
pub(super) const fn smaller(a: usize, b: usize) -> usize {
    if a < b { a } else { b }
}
