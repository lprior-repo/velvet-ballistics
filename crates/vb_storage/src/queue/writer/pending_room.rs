#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
pub(super) enum Room {
    Fits(u64),
    /// The bytes that the queue would hold, capped at the counter.
    TooMany(u64),
}

/// The bytes that wait after one more record.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (if pending + record > u64::MAX { Room::TooMany(u64::MAX) }
        else if pending + record > limit { Room::TooMany((pending + record) as u64) }
        else { Room::Fits((pending + record) as u64) }),
))]
pub(super) const fn hold(pending: u64, record: u64, limit: u64) -> Room {
    match pending.checked_add(record) {
        None => Room::TooMany(u64::MAX),
        Some(total) if total > limit => Room::TooMany(total),
        Some(total) => Room::Fits(total),
    }
}

/// The bytes that still wait after `written` bytes became durable, or nothing
/// when more was written than waited.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (if written <= pending { Some((pending - written) as u64) } else { None }),
))]
pub(super) const fn retire(pending: u64, written: u64) -> Option<u64> {
    pending.checked_sub(written)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
pub(super) enum Places {
    Free,
    Full,
    /// The queue holds more than it may; its own count is wrong.
    Broken,
}

/// Whether `wanted` more entries have a place.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (if held > capacity { Places::Broken }
        else if held + wanted > capacity { Places::Full }
        else { Places::Free }),
))]
pub(super) const fn places(held: usize, wanted: usize, capacity: usize) -> Places {
    match capacity.checked_sub(held) {
        None => Places::Broken,
        Some(free) if wanted > free => Places::Full,
        Some(_) => Places::Free,
    }
}

/// Once the partial batch size overflows, later rows (including retained
/// inputs) cannot turn the refusal back into a representable total.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == match prior {
        None => None,
        Some(bytes) => if bytes + row > u64::MAX { None } else { Some((bytes + row) as u64) },
    },
))]
pub(super) const fn charge_batch(prior: Option<u64>, row: u64) -> Option<u64> {
    match prior {
        Some(bytes) => bytes.checked_add(row),
        None => None,
    }
}
