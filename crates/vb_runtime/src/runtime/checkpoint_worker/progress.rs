use crate::shard::checkpoint_due;

#[derive(Default, Copy, Clone)]
#[cfg_attr(flux, flux_rs::refined_by(saved: int, too_large: int, attempted: int))]
pub(super) struct Progress {
    #[cfg_attr(flux, flux::field(u64[saved]))]
    saved: u64,
    #[cfg_attr(flux, flux::field(u64[too_large]))]
    too_large: u64,
    #[cfg_attr(flux, flux::field(u64[attempted]))]
    attempted: u64,
}

// Keep the comparison visible to Flux, which has no Ord::max contract.
#[cfg_attr(flux, flux_rs::sig(fn(left: u64, right: u64)
    -> u64[if left > right { left } else { right }]))]
fn high_water(left: u64, right: u64) -> u64 {
    if left > right { left } else { right }
}

impl Progress {
    // An over-cap image cannot shrink by retrying it on every incoming row.
    #[cfg_attr(flux, flux_rs::sig(fn(self: Self[@s, @l, @a])
        -> u64[if s > l { s } else { l }]))]
    pub(super) fn interval_base(self) -> u64 {
        high_water(self.saved, self.too_large)
    }

    #[cfg_attr(flux, flux_rs::sig(fn(self: &strg Self[@s, @l, @a], rows: u64)
        ensures self: Self[s, if rows > l { rows } else { l }, a]))]
    pub(super) fn oversized(&mut self, rows: u64) {
        self.too_large = high_water(self.too_large, rows);
    }

    #[cfg_attr(flux, flux_rs::sig(fn(self: Self[@s, @l, @a], rows: u64, every: u64)
        -> bool[rows > a && every > 0 && s + every <= rows && l + every <= rows]))]
    pub(super) fn ready(self, rows: u64, every: u64) -> bool {
        rows > self.attempted && checkpoint_due::due(rows, self.interval_base(), every, true)
    }

    #[cfg_attr(flux, flux_rs::sig(fn(self: &strg Self[@s, @l, @a], rows: u64)
        ensures self: Self[s, l, if rows > a { rows } else { a }]))]
    pub(super) fn started(&mut self, rows: u64) {
        self.attempted = high_water(self.attempted, rows);
    }

    #[cfg_attr(flux, flux_rs::sig(fn(self: &strg Self[@s, @l, @a], rows: u64)
        ensures self: Self[if rows > s { rows } else { s }, l, a]))]
    pub(super) fn published(&mut self, rows: u64) {
        self.saved = high_water(self.saved, rows);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn attempted_prefix_does_not_charge_another_interval() {
        let mut progress = Progress::default();
        progress.oversized(200);
        progress.started(300);
        assert!(progress.ready(455, 255));
    }

    #[test]
    fn stale_publication_cannot_shorten_oversize_backoff() {
        let mut progress = Progress::default();
        progress.published(100);
        progress.oversized(200);
        progress.published(50);
        assert_eq!(progress.saved, 100);
        assert!(!progress.ready(456, 257));
        assert!(progress.ready(457, 257));
    }

    #[test]
    fn wide_interval_after_duplicate_attempt_keeps_exact_boundary() {
        let mut progress = Progress::default();
        let interval = 1_u64 << 32;
        progress.published(interval);
        progress.oversized(u64::from(u32::MAX));
        progress.started(interval);
        progress.started(interval);
        assert!(progress.ready(1_u64 << 33, interval));
    }

    #[test]
    fn maximum_interval_fits_only_before_the_first_nonzero_cut() {
        let mut progress = Progress::default();
        assert!(progress.ready(u64::MAX, u64::MAX));
        progress.oversized(10);
        progress.published(8);
        assert!(!progress.ready(u64::MAX, u64::MAX));
    }

    #[test]
    fn stale_updates_preserve_each_watermark_at_the_last_interval() {
        let mut progress = Progress::default();
        progress.started(u64::MAX - 1);
        progress.started(0);
        progress.oversized(u64::MAX - 3);
        progress.oversized(0);
        progress.published(u64::MAX - 4);
        progress.published(0);
        assert_eq!(progress.attempted, u64::MAX - 1);
        assert_eq!(progress.too_large, u64::MAX - 3);
        assert_eq!(progress.saved, u64::MAX - 4);
        assert!(!progress.ready(u64::MAX - 1, 1));
        assert!(!progress.ready(u64::MAX, 0));
        assert!(progress.ready(u64::MAX, 3));
        assert!(!progress.ready(u64::MAX, 4));
        progress.published(u64::MAX);
        assert!(!progress.ready(u64::MAX, 1));
    }

    #[test]
    fn worker_oversize_waits_one_interval_without_claiming_publication() {
        let mut progress = Progress::default();
        progress.published(10);
        progress.started(22);
        progress.oversized(22);
        assert_eq!(progress.saved, 10);
        assert!(!progress.ready(23, 10));
        assert!(!progress.ready(31, 10));
        assert!(progress.ready(32, 10));
        progress.started(32);
        assert!(progress.ready(33, 10));
        progress.published(33);
        assert!(!progress.ready(42, 10));
        assert!(progress.ready(43, 10));
    }

    #[test]
    fn worker_mid_step_at_ten_does_not_suppress_pause_at_eleven() {
        let mut progress = Progress::default();
        assert!(progress.ready(10, 10));
        progress.started(10);
        assert!(!progress.ready(10, 10));
        assert!(!checkpoint_due::due(10, progress.saved, 10, false));
        assert!(progress.ready(11, 10));
        assert!(checkpoint_due::due(11, progress.saved, 10, true));
        progress.started(11);
        progress.published(11);
        progress.published(9);
        assert!(!progress.ready(20, 10));
        assert!(progress.ready(21, 10));
        progress.started(21);
        assert!(!progress.ready(21, 10));
        assert!(progress.ready(22, 10));
        assert_eq!(progress.saved, 11);
    }
}
