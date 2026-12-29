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
