use crate::shard::checkpoint_due;

#[derive(Default, Copy, Clone)]
pub(super) struct Progress {
    saved: u64,
    too_large: u64,
    attempted: u64,
}

impl Progress {
    // An over-cap image cannot shrink by retrying it on every incoming row.
    pub(super) fn interval_base(self) -> u64 {
        self.saved.max(self.too_large)
    }

    pub(super) fn oversized(&mut self, rows: u64) {
        self.too_large = self.too_large.max(rows);
    }

    pub(super) fn ready(self, rows: u64, every: u64) -> bool {
        rows > self.attempted && checkpoint_due::due(rows, self.interval_base(), every, true)
    }

    pub(super) fn started(&mut self, rows: u64) {
        self.attempted = self.attempted.max(rows);
    }

    pub(super) fn published(&mut self, rows: u64) {
        self.saved = self.saved.max(rows);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
