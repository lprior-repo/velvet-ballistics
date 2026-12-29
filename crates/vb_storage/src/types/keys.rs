#![forbid(unsafe_code)]

use vb_core::{ActionId, RunId, WorkflowId};

use super::EventSeq;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RecordEnvelope {
    pub magic: u32,
    pub schema_version: u16,
    pub record_kind: u16,
    pub sequence: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RecordHeader {
    pub magic: u32,
    pub schema_version: u16,
    pub record_kind: u16,
    pub header_len: u32,
    pub payload_len: u32,
    pub sequence: u64,
    pub payload_digest: [u8; crate::constants::DIGEST_BYTES],
    pub header_checksum: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
#[non_exhaustive]
pub enum IndexStatusState {
    Submitted = 0,
    Active = 1,
    Completed = 2,
    Other(u8) = 255,
}

impl IndexStatusState {
    #[must_use]
    pub const fn from_u8(value: u8) -> Self {
        match value {
            0 => Self::Submitted,
            1 => Self::Active,
            2 => Self::Completed,
            _ => Self::Other(value),
        }
    }

    #[must_use]
    pub const fn to_u8(self) -> u8 {
        match self {
            Self::Submitted => 0,
            Self::Active => 1,
            Self::Completed => 2,
            Self::Other(v) => v,
        }
    }

    pub fn to_u8_checked(self) -> Result<u8, crate::error::JournalError> {
        let byte = self.to_u8();
        if !crate::status_byte::index_status_allowed(
            matches!(self, Self::Other(_)),
            byte,
            crate::constants::MIN_OTHER_STATUS_BYTE,
        ) {
            return Err(crate::error::JournalError::IndexStatusStateCollision {
                byte,
                min: crate::constants::MIN_OTHER_STATUS_BYTE,
            });
        }
        Ok(byte)
    }

    #[allow(dead_code)]
    const _INDEX_STATUS_STATE_EXHAUSTIVE: () = {
        fn _check(state: IndexStatusState) -> u8 {
            match state {
                IndexStatusState::Submitted => 0,
                IndexStatusState::Active => 1,
                IndexStatusState::Completed => 2,
                IndexStatusState::Other(v) => v,
            }
        }
    };
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum StorageKey {
    WorkflowSource {
        digest: [u8; crate::constants::DIGEST_BYTES],
    },
    CompiledIr {
        digest: [u8; crate::constants::DIGEST_BYTES],
    },
    RunHeader {
        run: RunId,
    },
    RunEvent {
        run: RunId,
        seq: EventSeq,
    },
    RunSnapshot {
        run: RunId,
        seq: EventSeq,
    },
    RunCheckpoint {
        run: RunId,
        seq: EventSeq,
    },
    Blob {
        digest: [u8; crate::constants::DIGEST_BYTES],
    },
    IndexStatus {
        state: IndexStatusState,
        timestamp: u64,
        run: RunId,
    },
    IndexWorkflow {
        workflow: WorkflowId,
        run: RunId,
    },
    IndexAction {
        action: ActionId,
        run: RunId,
        step: vb_core::StepIdx,
    },
}
