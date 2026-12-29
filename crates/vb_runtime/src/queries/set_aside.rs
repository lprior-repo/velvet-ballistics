use super::{RunId, SET_ASIDE_LIMIT, VecDeque};
use std::collections::BTreeMap;

/// Capacity deferrals remain visible until retried, even if the refusal cache rolls over.
pub const WAITING_RUN_LIMIT: usize = 65_536;

/// One stored run that the server did not take up, with its reason.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SetAsideRecord {
    pub run: RunId,
    pub reason: String,
}

/// The bounded list of stored runs set aside at startup or while waiting.
#[derive(Debug, Default)]
pub struct SetAsideStore {
    entries: VecDeque<SetAsideRecord>,
    waiting: BTreeMap<RunId, SetAsideRecord>,
}

impl SetAsideStore {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    #[must_use]
    pub fn register_waiting(&mut self, run: RunId, reason: String) -> bool {
        if self.waiting.len() >= WAITING_RUN_LIMIT || self.waiting.contains_key(&run) {
            return false;
        }
        self.entries.retain(|record| record.run != run);
        let _previous = self.waiting.insert(run, SetAsideRecord { run, reason });
        true
    }

    #[must_use]
    pub fn waiting_count(&self) -> u64 {
        u64::try_from(self.waiting.len()).unwrap_or(u64::MAX)
    }

    pub fn record(&mut self, run: RunId, reason: String) {
        self.remove(run);
        while self.entries.len() >= SET_ASIDE_LIMIT {
            if self.entries.pop_front().is_none() {
                return;
            }
        }
        self.entries.push_back(SetAsideRecord { run, reason });
    }

    /// Removes a run that is no longer set aside, such as when a deferred run
    /// gets a place and recovery resumes it.
    pub fn remove(&mut self, run: RunId) {
        let _previous = self.waiting.remove(&run);
        self.entries.retain(|record| record.run != run);
    }

    /// Entries from `from_run` onward, at most `limit` of them, and whether
    /// more remain past the answer.
    pub fn page(&self, from_run: RunId, limit: u32) -> (Vec<SetAsideRecord>, bool) {
        let cap = usize::try_from(limit).unwrap_or(usize::MAX);
        let cap = cap.min(SET_ASIDE_LIMIT);
        // Keep insertion order for eviction, but page in cursor order.
        let mut matching: Vec<_> = self.entries.iter().filter(|r| r.run >= from_run).collect();
        // At most cap + 1 deferred records can influence this page.
        matching.extend(
            self.waiting
                .range(from_run..)
                .take(cap.saturating_add(1))
                .map(|(_, entry)| entry),
        );
        matching.sort_unstable_by_key(|r| r.run);
        let more = matching.len() > cap;
        let entries = matching.into_iter().take(cap).cloned().collect();
        (entries, more)
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.entries.len().saturating_add(self.waiting.len())
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty() && self.waiting.is_empty()
    }

    #[must_use]
    pub fn total(&self) -> u64 {
        u64::try_from(self.len()).unwrap_or(u64::MAX)
    }
}
