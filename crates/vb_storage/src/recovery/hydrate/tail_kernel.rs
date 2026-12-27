#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
pub(super) enum TailRow {
    Next,
    /// The snapshot already holds what this row says.
    Covered,
    /// A row between the last one and this one is missing or repeated.
    Gap,
}

/// Judges one row that follows a snapshot. `previous` is the sequence of the
/// row before it, or the snapshot's own. The last number is never issued.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (if row <= snapshot { TailRow::Covered }
        else if row == previous + 1 && row < u64::MAX { TailRow::Next }
        else { TailRow::Gap }),
))]
pub(super) const fn tail_row(snapshot: u64, previous: u64, row: u64) -> TailRow {
    if row <= snapshot {
        return TailRow::Covered;
    }
    match previous.checked_add(1) {
        Some(next) if row == next && next < u64::MAX => TailRow::Next,
        _ => TailRow::Gap,
    }
}
