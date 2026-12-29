#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

/// Returns whether a checkpoint interval has elapsed at a pause.
/// Both positions count rows, not the zero-based sequence of the last row.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (paused && every > 0 && last as int + every as int <= rows as int),
))]
#[must_use]
#[cfg_attr(flux, flux_rs::sig(fn(rows: u64, last: u64, every: u64, paused: bool)
    -> bool[paused && every > 0 && last + every <= rows]))]
pub(crate) const fn due(rows: u64, last: u64, every: u64, paused: bool) -> bool {
    paused && every != 0 && rows >= last && rows.saturating_sub(last) >= every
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
        assert!(!due(10, 10, 1, true));
        assert!(due(11, 10, 1, true));
    }

    #[test]
    fn sequence_regression_is_not_due() {
        assert!(!due(9, 10, 1, true));
    }
}

/// A turn cannot pass the durability fence, even near sequence exhaustion.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out <= synced,
    out as int <= next as int + 256,
    next < synced ==> next < out,
    synced as int <= next as int + 256 ==> out == synced,
    synced as int > next as int + 256 ==> out as int == next as int + 256,
))]
#[cfg_attr(flux, flux_rs::sig(fn(next: u64, synced: u64)
    -> u64[if synced <= next + 256 { synced } else { next + 256 }]))]
pub(crate) const fn end(next: u64, synced: u64) -> u64 {
    let limit = next.saturating_add(256);
    if limit < synced { limit } else { synced }
}

#[cfg(test)]
mod edge_tests {
    use super::*;

    #[test]
    fn consecutive_turns_only_restart_the_interval_after_a_save() {
        let max = u64::MAX;
        for (mut saved, mut cursor, synced, every, paused, expected) in [
            (
                0,
                max - 256,
                max,
                max,
                [true, true],
                [(max, true), (max, false)],
            ),
            (0, 255, 512, 257, [false, true], [(511, false), (512, true)]),
            (0, 0, 0, 0, [true, false], [(0, false), (0, false)]),
            (2, 1, 1, 2, [true, true], [(1, false), (1, false)]),
        ] {
            for (pause, outcome) in paused.into_iter().zip(expected) {
                cursor = end(cursor, synced);
                let write = due(cursor, saved, every, pause);
                assert_eq!((cursor, write), outcome);
                if write {
                    saved = cursor;
                }
            }
        }
    }

    #[test]
    fn interval_and_slice_boundaries() {
        assert!(!due(u64::MAX, 0, 0, true));
        assert!(!due(4096, 0, 4096, false));
        assert!(due(4097, 1, 4096, true));
        assert!(!due(4096, 1, 4096, true));
        assert!(!due(0, u64::MAX, 1, true));
        assert!(!due(u64::MAX, u64::MAX, 1, true));
        assert_eq!(end(0, 257), 256);
        assert_eq!(end(256, 257), 257);
        assert_eq!(end(u64::MAX - 1, u64::MAX), u64::MAX);
    }
}
