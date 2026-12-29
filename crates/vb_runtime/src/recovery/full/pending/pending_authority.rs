#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

/// A pending ticket must belong to both the journal row and the run being restored.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (expected == ticket && expected == row && run_attempt > 0 && 0 < attempt <= capacity),
))]
#[cfg_attr(flux, flux_rs::sig(fn(expected: u64, row: u64, ticket: u64, run_attempt: u16, attempt: u16, capacity: u16)
    -> bool[expected == ticket && expected == row && run_attempt > 0 && 0 < attempt && attempt <= capacity]))]
pub(super) fn permits(
    expected: u64,
    row: u64,
    ticket: u64,
    run_attempt: u16,
    attempt: u16,
    capacity: u16,
) -> bool {
    let issued = super::retry::valid_ticket(attempt, capacity);
    expected == row && row == ticket && run_attempt != 0 && issued
}
