const CALLS: [&str; 5] = ["gate_identity::canonical", "gate_identity::binding", "gate_identity::display", "gate_identity::identified", "gate_identity::text"];

#[path = "crates/vb_core/src/manual_gate/approver.rs"]
mod pin_approver {
impl ApproverRole {
    pub fn new(name: String) -> Option<Self> {
        let name = name.trim().to_owned();
        if !super::gate_identity::text(name.is_empty(), name.len(), MAX_APPROVER_TEXT_LEN) {
            None
        } else {
            Some(Self { name })
        }
    }
}

impl ApproverRole {
    pub fn is_valid(&self) -> bool {
        super::gate_identity::canonical(
            self.name.len(),
            self.name.trim().len(),
            MAX_APPROVER_TEXT_LEN,
        )
    }
}

impl ApproverId {
    pub fn new(value: String) -> Option<Self> {
        let value = value.trim().to_owned();
        if !super::gate_identity::text(value.is_empty(), value.len(), MAX_APPROVER_TEXT_LEN) {
            None
        } else {
            Some(Self { value })
        }
    }
}

impl ApproverId {
    pub fn is_valid(&self) -> bool {
        super::gate_identity::canonical(
            self.value.len(),
            self.value.trim().len(),
            MAX_APPROVER_TEXT_LEN,
        )
    }
}
}

#[path = "crates/vb_core/src/manual_gate/gate.rs"]
mod pin_gate {
impl ManualGate {
    pub const fn evidence_display_required(&self) -> bool {
        super::gate_identity::display(matches!(self.risk, RiskClass::High), self.compensatable)
    }
}

impl ManualGate {
    pub fn is_structurally_valid(&self) -> bool {
        super::gate_identity::identified(
            self.id.get() != 0,
            self.run.get() != 0,
            self.action.get() != 0,
            self.required_role.is_valid(),
        )
    }
}
}

#[path = "crates/vb_core/src/manual_gate/binding.rs"]
mod pin_binding {
impl GateBinding {
    pub fn is_valid(&self) -> bool {
        super::gate_identity::binding(
            self.is_zero_digest(self.artifact_digest),
            self.is_zero_digest(self.policy_digest),
            self.is_zero_digest(self.input_digest),
            self.attempt != 0,
        )
    }
}

impl GateBinding {
    fn is_zero_digest(&self, digest: GateDigest) -> bool {
        digest.as_bytes() == [0; 32]
    }
}
}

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
}
