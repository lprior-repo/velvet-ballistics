use super::{ApproverId, GateDecision, GateDigest, GateId};
use crate::ids::RunId;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ApprovalReceipt {
    pub gate: GateId,
    pub run: RunId,
    pub decision: GateDecision,
    pub approver: ApproverId,
    pub evidence_bundle_digest: GateDigest,
    pub prompt_digest: GateDigest,
    pub decided_at_ms: u64,
    pub digest: GateDigest,
}

impl ApprovalReceipt {
    #[must_use]
    #[allow(clippy::too_many_arguments)]
    pub fn bind(
        gate: GateId,
        run: RunId,
        decision: GateDecision,
        approver: ApproverId,
        evidence_bundle_digest: GateDigest,
        prompt_digest: GateDigest,
        decided_at_ms: u64,
        digest: GateDigest,
    ) -> Option<Self> {
        if !super::receipt_shape::issuable(
            gate.get() != 0 && run.get() != 0,
            approver.is_valid(),
            digest != GateDigest::ZERO,
            matches!(decision, GateDecision::Approve | GateDecision::BreakGlass),
        ) {
            return None;
        }
        Some(Self {
            gate,
            run,
            decision,
            approver,
            evidence_bundle_digest,
            prompt_digest,
            decided_at_ms,
            digest,
        })
    }

    #[must_use]
    pub const fn digest(&self) -> GateDigest {
        self.digest
    }
}
