const CALLS: [&str; 3] = ["receipt_shape::bound", "receipt_shape::field", "receipt_shape::issuable"];

#[path = "crates/vb_core/src/manual_gate/record.rs"]
mod pin_record {
impl GateOutcomeRecord {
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
}

impl GateOutcomeRecord {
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
}

impl GateOutcomeRecord {
    pub fn matches_gate(&self, gate: &ManualGate) -> bool {
        self.gate == gate.id
            && self.run == gate.run
            && self.action == gate.action
            && self.evidence_bundle_digest == gate.evidence_bundle_digest
            && self.prompt_digest == gate.prompt_digest
            && self.escalation_policy_digest == gate.escalation_policy_digest
    }
}
}

#[path = "crates/vb_core/src/manual_gate/bound.rs"]
mod pin_bound {
impl BoundManualGate {
    pub fn is_structurally_valid(&self) -> bool {
        self.gate.is_structurally_valid() && self.binding.is_valid()
    }
}

impl BoundGateOutcomeRecord {
    pub fn is_structurally_valid(&self) -> bool {
        if !self.binding.is_valid() || !self.record.is_structurally_valid() {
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
}

impl BoundGateOutcomeRecord {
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
}

impl BoundGateOutcomeRecord {
    pub fn matches_bound_gate(&self, gate: &BoundManualGate) -> bool {
        self.record.matches_gate(&gate.gate)
            && self.binding == gate.binding
            && self.bound_receipt.as_ref().is_none_or(|bound| {
                bound.risk == gate.gate.risk && bound.separation == gate.gate.separation_of_duties
            })
    }
}
}

#[path = "crates/vb_core/src/manual_gate/receipt.rs"]
mod pin_receipt {
impl ApprovalReceipt {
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
}
}
