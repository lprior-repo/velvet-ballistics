use std::collections::HashMap;

use crate::ids::{ListId, SlotIdx, StepIdx};
use crate::value::Taint;

use super::super::ReplayError;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum SuspensionKind {
    ActionPending,
    AskPending,
    WaitUntil,
    WaitEvent,
}

impl SuspensionKind {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::ActionPending => "Do",
            Self::AskPending => "Ask",
            Self::WaitUntil => "WaitUntil",
            Self::WaitEvent => "WaitEvent",
        }
    }
}

impl core::fmt::Display for SuspensionKind {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str((*self).as_str())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum ReplayAction {
    Continue(StepIdx),
    Finished,
    Suspended { step: StepIdx, kind: SuspensionKind },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct ReplayCollectState {
    pub(super) source: ListId,
    pub(super) current_page: ListId,
    pub(super) cursor: usize,
    pub(super) page_size: usize,
    pub(super) item_count: usize,
    pub(super) limit: usize,
    pub(super) taint: Taint,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ReplayCollectStateSnapshot {
    pub source: ListId,
    pub current_page: ListId,
    pub cursor: usize,
    pub page_size: usize,
    pub item_count: usize,
    pub limit: usize,
    pub taint: Taint,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct ReplayCollectStartArgs {
    pub(super) source: SlotIdx,
    pub(super) limit: u32,
    pub(super) page_size: u32,
    pub(super) body: StepIdx,
    pub(super) done: StepIdx,
}

#[derive(Debug, Clone)]
pub struct ReplayCollectStates {
    pub(super) retry_limit: u16,
    entries: HashMap<SlotIdx, ReplayCollectState>,
}

impl Default for ReplayCollectStates {
    fn default() -> Self {
        Self {
            entries: HashMap::new(),
            retry_limit: crate::limits::NO_RETRY_ATTEMPTS,
        }
    }
}

impl ReplayCollectStates {
    /// Bind a non-shard driver's live policy. Rebind after restoring page snapshots.
    #[must_use]
    pub fn with_retry_limit(mut self, max_attempts: u16) -> Self {
        self.retry_limit = max_attempts;
        self
    }

    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    pub(super) fn upsert(&mut self, collector: SlotIdx, state: ReplayCollectState) {
        self.entries.insert(collector, state);
    }

    pub(super) fn find(
        &self,
        collector: SlotIdx,
        current_page: ListId,
    ) -> Result<ReplayCollectState, ReplayError> {
        self.entries
            .get(&collector)
            .filter(|state| state.current_page == current_page)
            .copied()
            .ok_or(ReplayError::Internal {
                reason: "collect pagination state missing during replay",
            })
    }

    pub(super) fn remove(&mut self, collector: SlotIdx) {
        self.entries.remove(&collector);
    }

    /// Every open collect, in the order of the slots.
    #[must_use]
    pub fn snapshots(&self) -> Vec<(SlotIdx, ReplayCollectStateSnapshot)> {
        let mut slots: Vec<SlotIdx> = self.entries.keys().copied().collect();
        slots.sort_unstable();
        slots
            .into_iter()
            .filter_map(|slot| Some((slot, self.snapshot(slot)?)))
            .collect()
    }

    #[must_use]
    pub fn from_snapshots(
        snapshots: impl IntoIterator<Item = (SlotIdx, ReplayCollectStateSnapshot)>,
    ) -> Self {
        let entries = snapshots
            .into_iter()
            .map(|(slot, state)| {
                let state = ReplayCollectState {
                    source: state.source,
                    current_page: state.current_page,
                    cursor: state.cursor,
                    page_size: state.page_size,
                    item_count: state.item_count,
                    limit: state.limit,
                    taint: state.taint,
                };
                (slot, state)
            })
            .collect();
        Self {
            entries,
            ..Self::default()
        }
    }

    #[must_use]
    pub fn snapshot(&self, collector: SlotIdx) -> Option<ReplayCollectStateSnapshot> {
        self.entries
            .get(&collector)
            .map(|state| ReplayCollectStateSnapshot {
                source: state.source,
                current_page: state.current_page,
                cursor: state.cursor,
                page_size: state.page_size,
                item_count: state.item_count,
                limit: state.limit,
                taint: state.taint,
            })
    }
}
