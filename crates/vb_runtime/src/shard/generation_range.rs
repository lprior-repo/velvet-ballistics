#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

/// The generations that one of `count` shards may issue: those above the first
/// number, up to and including the second.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    count == 0 ==> out is None,
    count > 0 ==> out == (if index * (u64::MAX / count) + u64::MAX / count <= u64::MAX {
        Some((
            (index * (u64::MAX / count)) as u64,
            (index * (u64::MAX / count) + u64::MAX / count) as u64,
        ))
    } else {
        None
    }),
))]
pub(crate) fn of_shard(index: u64, count: u64) -> Option<(u64, u64)> {
    let width = u64::MAX.checked_div(count)?;
    let base = index.checked_mul(width)?;
    Some((base, base.checked_add(width)?))
}
