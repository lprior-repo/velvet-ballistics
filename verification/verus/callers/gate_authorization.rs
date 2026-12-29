const CALLS: [&str; 2] = ["authorize", "separation_applies"];

#[path = "crates/vb_core/src/manual_gate/gate.rs"]
mod gate {
impl ManualGate {
    pub const fn separation_applies(&self) -> bool {
        super::separation_applies(
            matches!(self.risk, RiskClass::High),
            matches!(
                self.separation_of_duties,
                SeparationOfDuties::DistinctFromRequester
            ),
        )
    }

}
}

#[path = "crates/vb_runtime/src/manual_gate/evaluate.rs"]
mod evaluate {
fn authorize_decision(
    gate: &ManualGate,
    requester: &ApproverId,
    input: &GateDecisionInput,
) -> Result<(), GateError> {
    authorize(authorization_input(gate, requester, input))
        .map_err(|refusal| refusal_error(gate, input, refusal))
}

fn authorization_input(
    gate: &ManualGate,
    requester: &ApproverId,
    input: &GateDecisionInput,
) -> AuthorizationInput {
    AuthorizationInput {
        kind: authorization_kind(input.decision),
        high_risk: matches!(gate.risk, RiskClass::High),
        separation_distinct: matches!(
            gate.separation_of_duties,
            SeparationOfDuties::DistinctFromRequester
        ),
        requester_is_approver: *requester == input.approver,
        role_matches: input.approver_role == gate.required_role,
        break_glass_allowed: gate.break_glass_allowed,
        has_justification: reason_present(&input.break_glass_justification),
        evidence_shown: input.evidence_shown,
        evidence_required: gate.evidence_display_required(),
        has_reason: reason_present(&input.reason),
        reason_required: gate.approval_reason_required,
    }
}

}

#[path = "crates/vb_runtime/src/manual_gate/bound_receipt.rs"]
mod bound_receipt {
fn receipt_respects_gate_policy(receipt: &BoundApprovalReceipt, gate: &BoundManualGate) -> bool {
    let kind = match receipt.receipt.decision {
        GateDecision::Approve => AuthorizationKind::Approve,
        GateDecision::BreakGlass => AuthorizationKind::BreakGlass,
        GateDecision::Deny | GateDecision::RequestMoreEvidence | GateDecision::Delegate => {
            return false;
        }
    };
    authorize(AuthorizationInput {
        kind,
        high_risk: matches!(gate.gate.risk, RiskClass::High),
        separation_distinct: matches!(
            gate.gate.separation_of_duties,
            SeparationOfDuties::DistinctFromRequester
        ),
        requester_is_approver: receipt.requester == receipt.receipt.approver,
        role_matches: receipt.approver_role == gate.gate.required_role,
        break_glass_allowed: gate.gate.break_glass_allowed,
        // A receipt records no justification, reason or evidence display; evaluation
        // checked those before the receipt existed, so only the policy facts remain here.
        has_justification: true,
        evidence_shown: true,
        evidence_required: false,
        has_reason: true,
        reason_required: false,
    })
    .is_ok()
}

}

#[path = "crates/vb_runtime/src/manual_gate/recovery_authorization.rs"]
mod recovered {
pub(crate) const fn authorize_recovered(
    decision: GateDecision,
    input: AuthorizationInput,
) -> Result<(), AuthorizationRefusal> {
    authorize(AuthorizationInput {
        kind: recovery_authorization_kind(decision),
        ..input
    })
}
}
