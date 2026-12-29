#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

/// A pending ticket must belong to both the journal row and the run being restored.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (expected == ticket && expected == row && run_attempt > 0 && issued),
))]
pub(super) const fn permits(
    expected: u64,
    row: u64,
    ticket: u64,
    run_attempt: u16,
    issued: bool,
) -> bool {
    expected == row && row == ticket && run_attempt != 0 && issued
}
