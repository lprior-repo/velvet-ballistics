#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == !(used > limit),
))]
#[cfg_attr(flux, flux_rs::sig(fn(used: usize, limit: usize) -> bool[used <= limit]))]
pub(super) const fn fits_count(used: usize, limit: usize) -> bool {
    used <= limit
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == !(amount > cap),
))]
#[cfg_attr(flux, flux_rs::sig(fn(amount: u64, cap: u64) -> bool[amount <= cap]))]
pub(super) const fn fits_amount(amount: u64, cap: u64) -> bool {
    amount <= cap
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (budget >= 1),
))]
#[cfg_attr(flux, flux_rs::sig(fn(budget: u64) -> bool[budget > 0]))]
pub(super) const fn positive(budget: u64) -> bool {
    budget != 0
}
