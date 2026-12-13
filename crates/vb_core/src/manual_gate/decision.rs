use super::{ApproverId, ApproverRole, GateDecision, GateDigest, GateId};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GateDecisionInput {
    pub gate: GateId,
    pub decision: GateDecision,
    pub approver: ApproverId,
    pub approver_role: ApproverRole,
    pub requester: ApproverId,
    pub reason: Option<String>,
    pub evidence_shown: bool,
    pub evidence_bundle_digest: GateDigest,
    pub delegated_to: Option<ApproverId>,
    pub break_glass_justification: Option<String>,
    pub decided_at_ms: u64,
}
