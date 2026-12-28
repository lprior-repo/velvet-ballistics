const CALLS: [&str; 2] = ["participants::check", "participants::submitted"];

#[path = "crates/vb_runtime/src/manual_gate/evaluate.rs"]
mod pin_evaluate {
pub fn evaluate_decision(
    gate: &ManualGate,
    opened_at_ms: u64,
    requester: &ApproverId,
    input: &GateDecisionInput,
) -> Result<GateOutcomeRecord, GateError> {
    validate_decision_identity(gate, requester, input)?;
    validate_decision_window(gate, opened_at_ms, input)?;

    let mut record = decision_record(
        GateRecordContext {
            gate,
            requester,
            opened_at_ms,
            decided_at_ms: input.decided_at_ms,
        },
        input,
    );
    apply_decision(gate, requester, input, &mut record)?;
    validate_decision_record(record)
}

pub(super) fn check_participants(
    gate: bool,
    approver: bool,
    requester: bool,
) -> Result<(), GateError> {
    use super::participants::Invalid;
    match super::participants::check(gate, approver, requester) {
        None => Ok(()),
        Some(Invalid::Gate) => Err(GateError::InvalidGate),
        Some(Invalid::Approver) => Err(GateError::InvalidApprover),
        Some(Invalid::Requester) => Err(GateError::InvalidRequester),
    }
}

fn validate_decision_identity(
    gate: &ManualGate,
    requester: &ApproverId,
    input: &GateDecisionInput,
) -> Result<(), GateError> {
    check_participants(
        gate.is_structurally_valid(),
        input.approver.is_valid(),
        requester.is_valid(),
    )?;
    if !super::participants::submitted(
        input.requester == *requester,
        input.approver_role.is_valid(),
    ) {
        return Err(if input.requester != *requester {
            GateError::RequesterMismatch
        } else {
            GateError::InvalidRole
        });
    }
    if input.gate != gate.id {
        return Err(GateError::GateIdMismatch {
            expected: gate.id.get(),
            submitted: input.gate.get(),
        });
    }
    Ok(())
}

fn validate_decision_window(
    gate: &ManualGate,
    opened_at_ms: u64,
    input: &GateDecisionInput,
) -> Result<(), GateError> {
    check_decision_window(gate, opened_at_ms, input.decided_at_ms)?;
    if input.evidence_bundle_digest != gate.evidence_bundle_digest {
        return Err(GateError::EvidenceDigestMismatch);
    }
    Ok(())
}

fn apply_decision(
    gate: &ManualGate,
    requester: &ApproverId,
    input: &GateDecisionInput,
    record: &mut GateOutcomeRecord,
) -> Result<(), GateError> {
    match input.decision {
        GateDecision::Approve => apply_approval(gate, requester, input, record),
        GateDecision::Deny | GateDecision::RequestMoreEvidence => {
            authorize_decision(gate, requester, input)
        }
        GateDecision::Delegate => apply_delegation(gate, requester, input, record),
        GateDecision::BreakGlass => apply_break_glass(gate, requester, input, record),
    }
}

const fn authorization_kind(decision: GateDecision) -> AuthorizationKind {
    match decision {
        GateDecision::Approve => AuthorizationKind::Approve,
        GateDecision::BreakGlass => AuthorizationKind::BreakGlass,
        GateDecision::Deny | GateDecision::RequestMoreEvidence | GateDecision::Delegate => {
            AuthorizationKind::RoleOnly
        }
    }
}

fn validate_decision_record(record: GateOutcomeRecord) -> Result<GateOutcomeRecord, GateError> {
    if !record.is_structurally_valid() {
        return Err(GateError::InvalidRecord);
    }
    Ok(record)
}

pub fn evaluate_timeout(
    gate: &ManualGate,
    requester: &ApproverId,
    opened_at_ms: u64,
    now_ms: u64,
) -> Result<GateOutcomeRecord, GateError> {
    check_participants(gate.is_structurally_valid(), true, requester.is_valid())?;
    check_escalation_window(gate, opened_at_ms, now_ms)?;
    Ok(timeout_record(GateRecordContext {
        gate,
        requester,
        opened_at_ms,
        decided_at_ms: now_ms,
    }))
}
}

#[path = "crates/vb_runtime/src/manual_gate/bound_open.rs"]
mod pin_bound_open {
pub(crate) fn check_bound_open(
    gate: &BoundManualGate,
    opened_at_ms: u64,
    requester: &ApproverId,
) -> Result<(), GateError> {
    super::evaluate::check_participants(gate.is_structurally_valid(), true, requester.is_valid())?;
    gate_deadline(&gate.gate, opened_at_ms)?;
    Ok(())
}
}
