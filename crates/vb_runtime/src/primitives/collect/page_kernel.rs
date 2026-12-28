#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

/// Where the page that starts at `cursor` ends, or nothing when the cursor is
/// behind the last item. Only the last page may be short.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (if cursor > count { None }
        else if size <= count - cursor { Some((cursor + size) as usize) }
        else { Some(count) }),
))]
pub(super) const fn page_end(cursor: usize, size: usize, count: usize) -> Option<usize> {
    match count.checked_sub(cursor) {
        None => None,
        Some(left) if size <= left => cursor.checked_add(size),
        Some(_) => Some(count),
    }
}

/// Whether a number of items or a page size stays within the declared limit.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures out == (count <= limit)))]
#[cfg_attr(flux, flux_rs::sig(fn(count: usize, limit: usize) -> bool[count <= limit]))]
pub(super) const fn within(count: usize, limit: usize) -> bool {
    count <= limit
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures out == (size > 0)))]
#[cfg_attr(flux, flux_rs::sig(fn(size: usize) -> bool[size > 0]))]
pub(super) const fn progresses(size: usize) -> bool {
    size != 0
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures out == (actual == expected)))]
#[cfg_attr(flux, flux_rs::sig(fn(actual: usize, expected: usize) -> bool[actual == expected]))]
pub(super) const fn stable(actual: usize, expected: usize) -> bool {
    actual == expected
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures out == (elapsed <= limit)))]
#[cfg_attr(flux, flux_rs::sig(fn(elapsed: u64, limit: u64) -> bool[elapsed <= limit]))]
pub(super) const fn timely(elapsed: u64, limit: u64) -> bool {
    elapsed <= limit
}
