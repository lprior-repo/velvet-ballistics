const CALLS: [&str; 3] = ["record_binding::extend", "record_binding::paired", "record_binding::same_gate"];

#[path = "crates/vb_core/src/manual_gate/record.rs"]
mod pin_record {
impl GateOutcomeRecord {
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
}

#[path = "crates/vb_core/src/manual_gate/bound.rs"]
mod pin_bound {
impl BoundManualGate {
    pub fn is_structurally_valid(&self) -> bool {
        super::record_binding::paired(self.gate.is_structurally_valid(), self.binding.is_valid())
    }
}

impl BoundGateOutcomeRecord {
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
}

impl BoundGateOutcomeRecord {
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
}
