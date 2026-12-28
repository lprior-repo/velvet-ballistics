#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

/// A row about the wait or the question of one step.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Row {
    Scheduled { seq: u64, attempt: u16 },
    Resolved { attempt: u16 },
}

/// The schedule that is open behind the row, by its place and its attempt. Only a
/// resolution of the same attempt closes it, and attempt 0 was never issued.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (match row {
        Row::Scheduled { seq, attempt } => if attempt == 0 { None } else { Some((seq, attempt)) },
        Row::Resolved { attempt } => match open {
            Some((_, of)) if of == attempt => None,
            _ => open,
        },
    }),
))]
pub(super) const fn after(open: Option<(u64, u16)>, row: Row) -> Option<(u64, u16)> {
    match row {
        Row::Scheduled { attempt: 0, .. } => None,
        Row::Scheduled { seq, attempt } => Some((seq, attempt)),
        Row::Resolved { attempt } => match open {
            Some((_, of)) if of == attempt => None,
            _ => open,
        },
    }
}

/// Whether a deadline can still belong to a schedule that comes at `seq` or later.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures out == (names >= seq)))]
pub(super) const fn still_counts(names: u64, seq: u64) -> bool {
    names >= seq
}
