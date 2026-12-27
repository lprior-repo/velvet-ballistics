#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

// The new total, or nothing when it would pass the limit or the counter.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (if used + added <= limit { Some((used + added) as u64) } else { None }),
))]
pub const fn within(used: u64, added: u64, limit: u64) -> Option<u64> {
    match used.checked_add(added) {
        Some(total) if total <= limit => Some(total),
        _ => None,
    }
}

// The bytes of one arena entry. A product or sum past the counter is charged as
// the largest number, so it is refused by every limit below that number.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (if entry + count * unit <= u64::MAX { entry + count * unit } else { u64::MAX as int }),
))]
pub(crate) const fn entry_bytes(entry: u64, count: u64, unit: u64) -> u64 {
    match count.checked_mul(unit) {
        Some(payload) => match entry.checked_add(payload) {
            Some(total) => total,
            None => u64::MAX,
        },
        None => u64::MAX,
    }
}

// The height of a container over children whose greatest height is `child`.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (if child < limit { Some((child + 1) as u32) } else { None }),
))]
pub(crate) const fn height_over(child: u32, limit: u32) -> Option<u32> {
    if child < limit {
        child.checked_add(1)
    } else {
        None
    }
}
