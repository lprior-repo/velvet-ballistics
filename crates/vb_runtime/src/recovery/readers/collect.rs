#![forbid(unsafe_code)]

use super::{Checked, RowReader};
use crate::primitives::collect::{CollectStates, CollectStatesCheckpointV1};
use crate::{RuntimeError, RuntimeResult};
use vb_storage::JournalEvent;

/// The open collects of a run and the pages they delivered.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct CollectRows(Checked<CollectStates, Unreadable>);

/// A page row that no engine wrote.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Unreadable;

impl CollectRows {
    pub(crate) fn states(&self) -> RuntimeResult<&CollectStates> {
        self.0
            .state()
            .map_err(|Unreadable| RuntimeError::RecoveryCannotResume {
                reason: String::from("collect_states_missing"),
            })
    }
}

impl CollectRows {
    pub(crate) fn stored(&self) -> Option<CollectStatesCheckpointV1> {
        self.0.state().ok().map(CollectStates::checkpoint_v1)
    }

    pub(crate) fn from_stored(stored: CollectStatesCheckpointV1) -> Option<Self> {
        let states = CollectStates::from_checkpoint_v1(stored).ok()?;
        Some(Self(Checked::holding(states)))
    }
}

impl RowReader for CollectRows {
    fn push(&mut self, row: &JournalEvent) {
        self.0
            .apply(|states| states.hydrate_journal_event(row).map_err(|_| Unreadable));
    }
}
