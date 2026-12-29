//! One batch per startup scan, or per later attempt to resume a deferred run.
use std::collections::BTreeMap;

#[derive(Default)]
pub(super) struct CheckpointStats {
    attempts: u64,
    selected: u64,
    matches: u64,
    mismatches: u64,
    rejected: BTreeMap<String, u64>,
}

impl CheckpointStats {
    pub(super) fn record(
        &mut self,
        selected: Option<u64>,
        shadow: Option<bool>,
        rejected: impl IntoIterator<Item = impl Into<String>>,
    ) {
        self.attempts = self.attempts.saturating_add(1);
        self.selected = self.selected.saturating_add(u64::from(selected.is_some()));
        match shadow {
            Some(true) => self.matches = self.matches.saturating_add(1),
            Some(false) => self.mismatches = self.mismatches.saturating_add(1),
            None => {}
        }
        for reason in rejected {
            let count = self.rejected.entry(reason.into()).or_default();
            *count = count.saturating_add(1);
        }
    }

    pub(super) fn take_lines(&mut self) -> Vec<String> {
        if self.attempts == 0 {
            return Vec::new();
        }
        let batch = std::mem::take(self);
        let mut lines = vec![format!(
            "checkpoint startup: attempts={} selected={} shadow_matches={} shadow_mismatches={}",
            batch.attempts, batch.selected, batch.matches, batch.mismatches
        )];
        for (reason, count) in batch.rejected {
            lines.push(format!(
                "checkpoint rejected: reason={reason} count={count}"
            ));
        }
        lines
    }
}
/// Emit at counts 1, 2, 4, ... independently for each category. Persistent
/// faults cannot flood stderr or expose journal data, errors or run IDs.
pub(super) fn worker_notice(before: (u64, u64), after: (u64, u64)) -> Option<String> {
    let crossed = |old, new: u64| new > old && new.is_power_of_two();
    let (oversized, failures) = after;
    (crossed(before.0, oversized) || crossed(before.1, failures))
        .then(|| format!("checkpoint worker: oversized={oversized} failures={failures}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fallback_and_shadow_disagreement_remain_visible_once() {
        let mut stats = CheckpointStats::default();
        assert!(stats.take_lines().is_empty());
        stats.record(Some(12), Some(true), ["Digest"]);
        stats.record(Some(30), Some(false), ["Digest", "Format"]);
        stats.record(None, None, ["Format"]);
        assert_eq!(
            stats.take_lines(),
            [
                "checkpoint startup: attempts=3 selected=2 shadow_matches=1 shadow_mismatches=1",
                "checkpoint rejected: reason=Digest count=2",
                "checkpoint rejected: reason=Format count=2",
            ]
        );
        assert!(stats.take_lines().is_empty());
        stats.record(Some(99), None, std::iter::empty::<&str>());
        assert_eq!(
            stats.take_lines(),
            ["checkpoint startup: attempts=1 selected=1 shadow_matches=0 shadow_mismatches=0"]
        );
    }
}

#[cfg(test)]
mod worker_tests {
    use super::worker_notice;

    #[test]
    fn worker_thresholds_are_independent_and_quiet_between_failures() {
        assert_eq!(worker_notice((0, 0), (0, 0)), None);
        assert_eq!(
            worker_notice((0, 0), (1, 0)).as_deref(),
            Some("checkpoint worker: oversized=1 failures=0")
        );
        assert_eq!(worker_notice((1, 0), (1, 0)), None);
        assert!(worker_notice((1, 0), (2, 0)).is_some());
        assert_eq!(worker_notice((2, 0), (3, 0)), None);
        assert_eq!(
            worker_notice((3, 0), (3, 1)).as_deref(),
            Some("checkpoint worker: oversized=3 failures=1")
        );
        assert_eq!(worker_notice((3, 1), (3, 1)), None);
        assert!(worker_notice((3, 1), (4, 1)).is_some());
        assert_eq!(worker_notice((4, u64::MAX), (4, u64::MAX)), None);
    }
}

#[cfg(test)]
#[path = "checkpoint_stats_replay.rs"]
mod checkpoint_stats_replay;
