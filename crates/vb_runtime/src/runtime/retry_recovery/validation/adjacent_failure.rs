#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

/// Run, step, action, action attempt in the immediately preceding row.
pub(crate) type Failure = (u64, u16, u16, u16);

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out <==> previous == Some(ticket),
))]
pub(crate) fn exact(previous: Option<Failure>, ticket: Failure) -> bool {
    match previous {
        None => false,
        Some(row) => {
            row.0 == ticket.0 && row.1 == ticket.1 && row.2 == ticket.2 && row.3 == ticket.3
        }
    }
}
