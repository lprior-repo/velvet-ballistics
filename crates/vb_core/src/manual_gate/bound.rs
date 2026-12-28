use super::{
    ApprovalReceipt, ApproverId, ApproverRole, GateBinding, GateDigest, GateOutcomeRecord,
    ManualGate, OperatorTrust, RiskClass, SeparationOfDuties,
};
use crate::ids::ActionId;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct OpeningSeq(u64);

impl OpeningSeq {
    #[must_use]
    pub const fn new(value: u64) -> Self {
        Self(value)
    }

    #[must_use]
    pub const fn get(self) -> u64 {
        self.0
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BoundManualGate {
    pub gate: ManualGate,
    pub binding: GateBinding,
}

impl BoundManualGate {
    #[must_use]
    pub fn is_structurally_valid(&self) -> bool {
        super::record_binding::paired(self.gate.is_structurally_valid(), self.binding.is_valid())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BoundApprovalReceipt {
    pub receipt: ApprovalReceipt,
    pub action: ActionId,
    pub requester: ApproverId,
    pub approver_role: ApproverRole,
    pub risk: RiskClass,
    pub separation: SeparationOfDuties,
    pub binding: GateBinding,
    pub opening_seq: OpeningSeq,
    pub operator_trust: OperatorTrust,
    pub digest: GateDigest,
}

impl BoundApprovalReceipt {
    #[must_use]
    pub const fn digest(&self) -> GateDigest {
        self.digest
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BoundGateOutcomeRecord {
    pub record: GateOutcomeRecord,
    pub binding: GateBinding,
    pub opening_seq: OpeningSeq,
    pub operator_trust: Option<OperatorTrust>,
    pub bound_receipt: Option<BoundApprovalReceipt>,
}

impl BoundGateOutcomeRecord {
    #[must_use]
    pub fn is_structurally_valid(&self) -> bool {
        if !super::record_binding::paired(
            self.record.is_structurally_valid(),
            self.binding.is_valid(),
        ) {
            return false;
        }
        let approval = matches!(
            self.record.outcome,
            super::GateOutcome::Approved | super::GateOutcome::BreakGlassApproved
        );
        let escalated = self.record.outcome == super::GateOutcome::Escalated;
        super::receipt_shape::bound(
            escalated,
            approval,
            self.operator_trust.is_some(),
            self.bound_receipt.is_some(),
        ) && self
            .bound_receipt
            .as_ref()
            .is_none_or(|bound| self.bound_receipt_matches(bound))
    }

    fn bound_receipt_matches(&self, bound: &BoundApprovalReceipt) -> bool {
        self.record.receipt.as_ref() == Some(&bound.receipt)
            && self.record.decision == Some(bound.receipt.decision)
            && self.record.gate == bound.receipt.gate
            && self.record.run == bound.receipt.run
            && self.record.action == bound.action
            && self.record.approver.as_ref() == Some(&bound.receipt.approver)
            && self.record.requester == bound.requester
            && self.record.approver_role.as_ref() == Some(&bound.approver_role)
            && self.binding == bound.binding
            && self.opening_seq == bound.opening_seq
            && self.operator_trust == Some(bound.operator_trust)
            && self.record.evidence_bundle_digest == bound.receipt.evidence_bundle_digest
            && self.record.prompt_digest == bound.receipt.prompt_digest
            && self.record.decided_at_ms == bound.receipt.decided_at_ms
            && bound.digest != GateDigest::ZERO
    }

    #[must_use]
    pub fn matches_bound_gate(&self, gate: &BoundManualGate) -> bool {
        super::record_binding::extend(
            self.record.matches_gate(&gate.gate),
            self.binding == gate.binding,
            self.bound_receipt
                .as_ref()
                .is_none_or(|bound| bound.risk == gate.gate.risk),
            self.bound_receipt
                .as_ref()
                .is_none_or(|bound| bound.separation == gate.gate.separation_of_duties),
        )
    }
}
