use crate::shard::checkpoint_due;

#[derive(Default, Copy, Clone)]
pub(super) struct Progress {
    pub(super) saved: u64,
    attempted: u64,
}

impl Progress {
    pub(super) fn ready(self, rows: u64, every: u64) -> bool {
        rows > self.attempted && checkpoint_due::due(rows, self.saved, every, true)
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
