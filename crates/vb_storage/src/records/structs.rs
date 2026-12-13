use super::status::RunHeaderStatus;

use vb_core::{RunId, WorkflowDigest, WorkflowId};

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct WorkflowSourceRecord {
    pub digest: WorkflowDigest,
    pub source: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct CompiledIrRecord {
    pub digest: WorkflowDigest,
    pub ir: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct RunHeaderRecord {
    pub run: RunId,
    pub workflow_id: WorkflowId,
    pub compiled_digest: WorkflowDigest,
    pub status: u8,
    pub accepted_at_ms: u64,
}

impl RunHeaderRecord {
    #[must_use]
    pub const fn run_header_status(&self) -> RunHeaderStatus {
        RunHeaderStatus::from_byte(self.status)
    }

    pub fn set_run_header_status(&mut self, status: RunHeaderStatus) {
        self.status = status.as_byte();
    }
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct BlobRecord {
    pub digest: [u8; crate::constants::DIGEST_BYTES],
    pub bytes: Vec<u8>,
}
