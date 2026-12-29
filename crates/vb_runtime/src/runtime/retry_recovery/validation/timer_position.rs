#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

/// Run, step, run attempt. The action attempt is a separate counter.
pub(crate) type Place = (u64, u16, u16);

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out <==> (checkpoint == row && ticket == row && seq == prior + 1
        && Some(next) == indexed),
))]
pub(crate) fn bound(
    checkpoint: Place,
    ticket: Place,
    row: Place,
    prior: u64,
    seq: u64,
    indexed: Option<u16>,
    next: u16,
) -> bool {
    checkpoint.0 == row.0
        && ticket.0 == row.0
        && ticket.1 == row.1
        && ticket.2 == row.2
        && checkpoint.2 == row.2
        && checkpoint.1 == row.1
        && prior.checked_add(1) == Some(seq)
        && indexed == Some(next)
}
