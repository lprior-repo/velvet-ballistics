#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
pub(crate) enum Keep {
    /// Put the frame on the free list.
    Store,
    /// Drop the free frames of another shape and ask again.
    MakeRoom,
    /// Give the frame back to the allocator.
    Drop,
}

/// What to do with the frame of a run that ended. `idle` frames of its shape
/// are free already and `pooled` bytes are free over all shapes.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    (out == Keep::Drop) == (idle >= max_idle || frame > limit),
    (out == Keep::Store) == (idle < max_idle && pooled + frame <= limit),
    (out == Keep::MakeRoom) == (idle < max_idle && frame <= limit && pooled + frame > limit),
))]
pub(crate) const fn on_release(
    idle: usize,
    max_idle: usize,
    pooled: u64,
    frame: u64,
    limit: u64,
) -> Keep {
    if idle >= max_idle || frame > limit {
        return Keep::Drop;
    }
    match limit.checked_sub(frame) {
        Some(room) if pooled <= room => Keep::Store,
        _ => Keep::MakeRoom,
    }
}

#[cfg(test)]
#[path = "keep/tests.rs"]
mod tests;
