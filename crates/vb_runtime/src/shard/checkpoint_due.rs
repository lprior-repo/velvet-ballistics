#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

/// Returns whether a checkpoint interval has elapsed at a pause.
#[must_use]
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (paused && every != 0 && rows >= last && rows - last >= every),
))]
pub(crate) const fn due(rows: u64, last: u64, every: u64, paused: bool) -> bool {
    paused && every != 0 && rows >= last && rows.saturating_sub(last) >= every
}

/// Caps one checkpoint replay slice at 256 synced rows.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out <= synced,
    out as int <= next as int + 256,
    next < synced ==> next < out,
    synced as int <= next as int + 256 ==> out == synced,
    synced as int > next as int + 256 ==> out as int == next as int + 256,
))]
pub(crate) const fn end(next: u64, synced: u64) -> u64 {
    let limit = next.saturating_add(256);
    if limit < synced { limit } else { synced }
}

#[cfg(test)]
mod tests {
    use super::due;

    #[test]
    fn disabled_interval_is_never_due() {
        assert!(!due(100, 0, 0, true));
    }

    #[test]
    fn pause_is_required() {
        assert!(!due(100, 0, 10, false));
    }

    #[test]
    fn interval_requires_enough_new_rows() {
        assert!(!due(9, 0, 10, true));
        assert!(due(10, 0, 10, true));
        assert!(due(10, 10, 1, true));
    }

    #[test]
    fn sequence_regression_is_not_due() {
        assert!(!due(9, 10, 1, true));
    }
}
