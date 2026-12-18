#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

// Keep the caller's resource-specific error intact on arithmetic failure.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (if current + requested <= u64::MAX {
        Ok((current + requested) as u64)
    } else {
        Err(overflow)
    }),
))]
pub(super) fn add_dim<E>(current: u64, requested: u64, overflow: E) -> Result<u64, E> {
    current.checked_add(requested).ok_or(overflow)
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (if requested <= current {
        Ok((current - requested) as u64)
    } else {
        Err(underflow)
    }),
))]
pub(super) fn sub_dim<E>(current: u64, requested: u64, underflow: E) -> Result<u64, E> {
    current.checked_sub(requested).ok_or(underflow)
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (requested <= available),
))]
#[cfg_attr(flux, flux_rs::sig(fn(requested: u64, available: u64) -> bool[requested <= available]))]
pub(super) fn fits(requested: u64, available: u64) -> bool {
    requested <= available
}
