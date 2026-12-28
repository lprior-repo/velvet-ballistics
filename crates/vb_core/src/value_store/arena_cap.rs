#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

/// Whether a store that holds `total` entries may take one more. A cap of zero
/// means that the store has no cap.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (cap == 0 || total < cap),
))]
#[cfg_attr(flux, flux_rs::sig(fn(total: u64, cap: u64) -> bool[cap == 0 || total < cap]))]
pub(super) const fn has_room(total: u64, cap: u64) -> bool {
    cap == 0 || total < cap
}
