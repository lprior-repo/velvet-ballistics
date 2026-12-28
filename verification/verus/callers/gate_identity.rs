const CALLS: [&str; 4] = ["gate_identity::binding", "gate_identity::display", "gate_identity::identified", "gate_identity::text"];

#[path = "crates/vb_core/src/manual_gate/approver.rs"]
mod pin_approver {
impl ApproverRole {
    pub fn new(name: String) -> Option<Self> {
        if !super::gate_identity::text(name.trim().is_empty(), name.len(), MAX_APPROVER_TEXT_LEN) {
            None
        } else {
            Some(Self { name })
        }
    }
}

impl ApproverRole {
    pub fn is_valid(&self) -> bool {
        super::gate_identity::text(
            self.name.trim().is_empty(),
            self.name.len(),
            MAX_APPROVER_TEXT_LEN,
        )
    }
}

impl ApproverId {
    pub fn new(value: String) -> Option<Self> {
        if !super::gate_identity::text(value.trim().is_empty(), value.len(), MAX_APPROVER_TEXT_LEN)
        {
            None
        } else {
            Some(Self { value })
        }
    }
}

impl ApproverId {
    pub fn is_valid(&self) -> bool {
        super::gate_identity::text(
            self.value.trim().is_empty(),
            self.value.len(),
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
        let approver_ok = match self.outcome {
            GateOutcome::Escalated => self.approver.is_none() && self.approver_role.is_none(),
            _ => {
                self.approver.as_ref().is_some_and(ApproverId::is_valid)
                    && self
                        .approver_role
                        .as_ref()
                        .is_some_and(ApproverRole::is_valid)
            }
        };
        if !approver_ok {
            return false;
        }
        let receipt_ok = match self.outcome {
            GateOutcome::Approved | GateOutcome::BreakGlassApproved => self
                .receipt
                .as_ref()
                .is_some_and(|receipt| self.receipt_matches(receipt)),
            _ => self.receipt.is_none(),
        };
        if !receipt_ok {
            return false;
        }
        let delegation_ok = match self.outcome {
            GateOutcome::Delegated => self.delegated_to.as_ref().is_some_and(ApproverId::is_valid),
            _ => self.delegated_to.is_none(),
        };
        if !delegation_ok {
            return false;
        }
        match self.outcome {
            GateOutcome::BreakGlassApproved => {
                self.break_glass
                    && self
                        .break_glass_justification
                        .as_ref()
                        .is_some_and(|text| !text.trim().is_empty())
            }
            _ => !self.break_glass && self.break_glass_justification.is_none(),
        }
    }
}
}
