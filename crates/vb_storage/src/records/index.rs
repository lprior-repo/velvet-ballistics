//! Enveloped index record payloads.
//!
//! Each index record carries the key data redundantly in its payload,
//! wrapped in the standard Fjall record envelope (magic, kind, CRC,
//! schema version, sequence). This enables typed validation and
//! corruption detection on index reads.

use vb_core::{ActionId, RunId, WorkflowId};

/// Index record payload for run status entries.
///
/// Maps run status → run ID. The key contains `run_id` and `state`;
/// the payload repeats `run_id` for CRC protection and validation.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct IndexStatusRecord {
    /// Run identifier (redundant with key, validated on read).
    pub run_id: RunId,
    /// State byte (redundant with key, validated on read).
    pub state: u8,
}

/// Index record payload for workflow→run entries.
///
/// Maps workflow ID + run sequence → run ID. The key contains both
/// `workflow_id` and `run_id`; the payload repeats them for CRC
/// protection and validation.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct IndexWorkflowRecord {
    /// Workflow identifier (redundant with key, validated on read).
    pub workflow_id: WorkflowId,
    /// Run identifier (redundant with key, validated on read).
    pub run_id: RunId,
}

/// Index record payload for action→run entries.
///
/// Maps action ID → run ID. The key contains both `action_id` and
/// `run_id`; the payload repeats them for CRC protection and validation.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct IndexActionRecord {
    /// Action identifier (redundant with key, validated on read).
    pub action_id: ActionId,
    /// Run identifier (redundant with key, validated on read).
    pub run_id: RunId,
}
