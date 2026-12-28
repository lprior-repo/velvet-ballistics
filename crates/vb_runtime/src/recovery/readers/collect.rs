#![forbid(unsafe_code)]

use super::{Checked, RowReader};
use crate::primitives::collect::CollectStates;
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

impl RowReader for CollectRows {
    fn push(&mut self, row: &JournalEvent) {
        self.0
            .apply(|states| states.hydrate_journal_event(row).map_err(|_| Unreadable));
    }
}
