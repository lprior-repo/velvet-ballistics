#![forbid(unsafe_code)]

use vb_core::{ActionId, RunId, WorkflowId};

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct IndexStatusRecord {
    pub run_id: RunId,
    pub state: u8,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct IndexWorkflowRecord {
    pub workflow_id: WorkflowId,
    pub run_id: RunId,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct IndexActionRecord {
    pub action_id: ActionId,
    pub run_id: RunId,
}
