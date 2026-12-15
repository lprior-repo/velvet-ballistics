#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (if current == u64::MAX || retired == u64::MAX {
        None
    } else if current >= retired {
        Some((current + 1) as u64)
    } else {
        Some((retired + 1) as u64)
    }),
))]
pub(crate) fn next_generation(current: u64, retired: u64) -> Option<u64> {
    let latest = current.max(retired);
    latest.checked_add(1)
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (current == captured),
))]
pub(crate) fn matches_generation(current: u64, captured: u64) -> bool {
    current == captured
}
