#![forbid(unsafe_code)]

use crate::{EventSeq, JournalError};
use vb_core::{ActionId, RunId, SlotIdx, StepIdx, WorkflowDigest};

#[derive(Debug)]
#[non_exhaustive]
pub enum RecoveryError {
    Journal(JournalError),
    WorkflowSourceDigestMismatch {
        expected: WorkflowDigest,
        found: WorkflowDigest,
    },
    CompiledIrDigestMismatch {
        expected: WorkflowDigest,
        found: WorkflowDigest,
    },
    ActionAbiMismatch {
        action_id: ActionId,
    },
    PolicyDigestMismatch {
        step: StepIdx,
    },
    NonIdempotentActionBlocked {
        action: ActionId,
        step: StepIdx,
    },
    ReplayDivergence {
        step: StepIdx,
        detail: String,
    },
    SlotTaintReadFailed {
        slot: SlotIdx,
    },
    CorruptSlotTaint {
        slot: SlotIdx,
    },
    NoRecoveryData {
        run: RunId,
    },
    CorruptSnapshot {
        run: RunId,
        seq: EventSeq,
    },
    MissingSnapshot {
        run: RunId,
        seq: EventSeq,
    },
    TerminalStateMismatch {
        expected: String,
        found: String,
    },
    FrameDimensionOverflow {
        run: RunId,
    },
    UnsupportedFrameSeed {
        run: RunId,
        reason: String,
    },
    ArtifactNotFound {
        digest: WorkflowDigest,
    },
    ArtifactDecodeFailed,
}

impl From<JournalError> for RecoveryError {
    fn from(inner: JournalError) -> Self {
        Self::Journal(inner)
    }
}

impl Eq for RecoveryError {}

pub type RecoveryResult<T> = Result<T, RecoveryError>;
