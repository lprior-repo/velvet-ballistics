use super::{
    ApprovalReceipt, ApproverId, ApproverRole, GateDecision, GateDigest, GateId, GateOutcome,
    ManualGate,
};
use crate::ids::{ActionId, RunId};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GateOutcomeRecord {
    pub gate: GateId,
    pub run: RunId,
    pub action: ActionId,
    pub decision: Option<GateDecision>,
    pub outcome: GateOutcome,
    pub approver: Option<ApproverId>,
    pub approver_role: Option<ApproverRole>,
    pub requester: ApproverId,
    pub reason: Option<String>,
    pub evidence_shown: bool,
    pub evidence_bundle_digest: GateDigest,
    pub prompt_digest: GateDigest,
    pub escalation_policy_digest: GateDigest,
    pub delegated_to: Option<ApproverId>,
    pub break_glass: bool,
    pub break_glass_justification: Option<String>,
    pub opened_at_ms: u64,
    pub decided_at_ms: u64,
    pub receipt: Option<ApprovalReceipt>,
}

impl GateOutcomeRecord {
    #[must_use]
    pub fn is_structurally_valid(&self) -> bool {
        if !super::gate_identity::identified(
            self.gate.get() != 0,
            self.run.get() != 0,
            self.action.get() != 0,
            self.requester.is_valid(),
        ) {
            return false;
        }
        let decision_matches = match (self.decision, self.outcome) {
            (Some(decision), outcome) => GateOutcome::from_decision(decision) == outcome,
            (None, GateOutcome::Escalated) => true,
            (None, _) => false,
        };
        if !decision_matches {
            return false;
        }
        let escalated = self.outcome == GateOutcome::Escalated;
        let approving = matches!(
            self.outcome,
            GateOutcome::Approved | GateOutcome::BreakGlassApproved
        );
        let emergency = self.outcome == GateOutcome::BreakGlassApproved;
        super::receipt_shape::field(
            !escalated,
            self.approver.is_some(),
            self.approver.as_ref().is_some_and(ApproverId::is_valid),
        ) && super::receipt_shape::field(
            !escalated,
            self.approver_role.is_some(),
            self.approver_role
                .as_ref()
                .is_some_and(ApproverRole::is_valid),
        ) && super::receipt_shape::field(
            approving,
            self.receipt.is_some(),
            self.receipt
                .as_ref()
                .is_some_and(|receipt| self.receipt_matches(receipt)),
        ) && super::receipt_shape::field(
            self.outcome == GateOutcome::Delegated,
            self.delegated_to.is_some(),
            self.delegated_to.as_ref().is_some_and(ApproverId::is_valid),
        ) && self.break_glass == emergency
            && super::receipt_shape::field(
                emergency,
                self.break_glass_justification.is_some(),
                self.break_glass_justification
                    .as_ref()
                    .is_some_and(|text| !text.trim().is_empty()),
            )
    }

    fn receipt_matches(&self, receipt: &ApprovalReceipt) -> bool {
        receipt.gate == self.gate
            && receipt.run == self.run
            && Some(receipt.decision) == self.decision
            && Some(&receipt.approver) == self.approver.as_ref()
            && receipt.evidence_bundle_digest == self.evidence_bundle_digest
            && receipt.prompt_digest == self.prompt_digest
            && receipt.decided_at_ms == self.decided_at_ms
            && receipt.digest != GateDigest::ZERO
    }

    #[must_use]
    pub fn matches_gate(&self, gate: &ManualGate) -> bool {
        super::record_binding::same_gate(
            self.gate == gate.id,
            self.run == gate.run,
            self.action == gate.action,
            self.evidence_bundle_digest == gate.evidence_bundle_digest,
            self.prompt_digest == gate.prompt_digest,
            self.escalation_policy_digest == gate.escalation_policy_digest,
        )
    }
}
