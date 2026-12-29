#![forbid(unsafe_code)]

use super::RowReader;
use crate::{RuntimeError, RuntimeResult};
use serde::{Deserialize, Serialize};
use vb_core::ids::WorkflowDigest;
use vb_storage::{EventSeq, JournalEvent as E};

/// The workflow that the run was accepted for, and the number of the last row.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct RowsRead {
    workflow: Option<WorkflowDigest>,
    last: Option<EventSeq>,
}

impl RowsRead {
    pub(crate) fn workflow(self) -> RuntimeResult<WorkflowDigest> {
        self.workflow
            .ok_or_else(|| cannot_resume("workflow_digest_missing_from_recovery_summary"))
    }

    pub(crate) const fn last(self) -> Option<EventSeq> {
        self.last
    }

    pub(crate) fn next_seq(self) -> RuntimeResult<EventSeq> {
        self.last
            .ok_or_else(|| cannot_resume("recovery_events_missing"))?
            .get()
            .checked_add(1)
            .map(EventSeq::new)
            .ok_or_else(|| RuntimeError::from(vb_storage::JournalError::SequenceOverflow))
    }
}

impl RowReader for RowsRead {
    fn push(&mut self, row: &E) {
        if let (None, E::RunAccepted { workflow, .. }) = (self.workflow, row) {
            self.workflow = Some(*workflow);
        }
        self.last = Some(row.seq());
    }
}

fn cannot_resume(reason: &str) -> RuntimeError {
    RuntimeError::RecoveryCannotResume {
        reason: String::from(reason),
    }
}
