#![forbid(unsafe_code)]
//! Enveloped index record payloads.
//!
//! Each index value repeats the identifiers that are already in its key. The
//! record envelope (magic, kind, CRC) then lets a read detect a corrupted or
//! misfiled value instead of trusting an empty marker.

use vb_core::{ActionId, RunId, WorkflowId};

/// Payload of an `index_status` value.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct IndexStatusRecord {
    /// Run identifier (redundant with the key, validated on read).
    pub run_id: RunId,
    /// Status state byte (redundant with the key, validated on read).
    pub state: u8,
}

/// Payload of an `index_workflow` value.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct IndexWorkflowRecord {
    /// Workflow identifier (redundant with the key, validated on read).
    pub workflow_id: WorkflowId,
    /// Run identifier (redundant with the key, validated on read).
    pub run_id: RunId,
}

/// Payload of an `index_action` value.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct IndexActionRecord {
    /// Action identifier (redundant with the key, validated on read).
    pub action_id: ActionId,
    /// Run identifier (redundant with the key, validated on read).
    pub run_id: RunId,
}
