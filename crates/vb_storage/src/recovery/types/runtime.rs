#![forbid(unsafe_code)]

use crate::EventSeq;
use vb_core::{CapabilitySet, RunId, RuntimePolicy, SlotIdx, WorkflowDigest};

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[non_exhaustive]
pub enum RecoveryTerminalState {
    Cancelled,
    Killed,
    Finished { result: SlotIdx },
    Failed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct RecoveryRuntimeSummary {
    pub run: RunId,
    pub first_seq: EventSeq,
    pub last_seq: EventSeq,
    pub workflow: Option<WorkflowDigest>,
    pub steps_started: u64,
    pub steps_succeeded: u64,
    pub actions_scheduled: u64,
    pub actions_resolved: u64,
    pub suspensions: u64,
    pub slots_written: u64,
    pub terminal: Option<RecoveryTerminalState>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecoveredRunAdmission {
    pub input_digest: crate::RunInputBinding,
    pub policy_pin: crate::RunPolicyPin,
    pub artifact_digest: WorkflowDigest,
    pub run_id: RunId,
    pub granted_capabilities: CapabilitySet,
    pub policy: RuntimePolicy,
    pub budget: Option<vb_core::AggregateResourceBudget>,
}
