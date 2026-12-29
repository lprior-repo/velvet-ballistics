#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

/// How one replayed row stands to the row that must come next.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
pub(crate) enum RowOrder {
    InOrder,
    WrongRun,
    Gap,
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (if !same_run { RowOrder::WrongRun }
        else if actual != expected { RowOrder::Gap }
        else { RowOrder::InOrder }),
))]
pub(crate) const fn judge(same_run: bool, expected: u64, actual: u64) -> RowOrder {
    if !same_run {
        RowOrder::WrongRun
    } else if actual != expected {
        RowOrder::Gap
    } else {
        RowOrder::InOrder
    }
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (if seq < u64::MAX { Some((seq + 1) as u64) } else { None }),
))]
pub(crate) const fn successor(seq: u64) -> Option<u64> {
    seq.checked_add(1)
}

/// A stored row is one row: the key that it lies under, the envelope around it
/// and the event inside give the same number.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (key == envelope && key == event),
))]
pub(crate) const fn one_number(key: u64, envelope: u64, event: u64) -> bool {
    key == envelope && key == event
}

#[cfg(test)]
#[path = "sequence_order_tests.rs"]
mod sequence_order_tests;
