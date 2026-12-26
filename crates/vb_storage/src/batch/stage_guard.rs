#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
pub(super) enum Growth {
    Fits(u64),
    OverLimit(u64),
    Overflow,
}

/// The bytes that a batch holds after one more row. A refused row adds nothing.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (match limit {
        Some(max) => if held + row > u64::MAX { Growth::OverLimit(u64::MAX) }
            else if held + row > max { Growth::OverLimit((held + row) as u64) }
            else { Growth::Fits((held + row) as u64) },
        None => if held + row > u64::MAX { Growth::Overflow } else { Growth::Fits((held + row) as u64) },
    }),
))]
pub(super) const fn grow(held: u64, row: u64, limit: Option<u64>) -> Growth {
    match (held.checked_add(row), limit) {
        (Some(total), Some(max)) if total > max => Growth::OverLimit(total),
        (Some(total), _) => Growth::Fits(total),
        (None, Some(_)) => Growth::OverLimit(u64::MAX),
        (None, None) => Growth::Overflow,
    }
}
