#![forbid(unsafe_code)]

use vb_core::ids::{RunId, WorkflowDigest};

#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StatusError {
    RunNotFound { run_id: RunId },
    Inconsistency { reason: String },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReplayExplainEntry {
    pub seq: u64,
    pub event_type: &'static str,
    pub workflow_digest: Option<WorkflowDigest>,
    pub record_kind: Option<vb_storage::RecordKind>,
    pub step: Option<u16>,
    pub action: Option<u16>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunReplayTimeline {
    pub run_id: RunId,
    /// Current attempt state, including lifecycle events covered by the snapshot.
    pub lifecycle: vb_core::workflow::LifecycleState,
    /// Highest durable snapshot sequence, not the first replayed row.
    pub snapshot_seq: Option<u64>,
    /// Current attempt journal tail strictly after the snapshot.
    pub entries: Vec<ReplayExplainEntry>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReplayTimeline {
    Valid { runs: Vec<RunReplayTimeline> },
    Empty,
}

pub mod replay;

pub use replay::{replay_explain, replay_explain_for_run};
