use super::bound_open::{check_decision_window, check_escalation_window};
use super::errors::GateError;
use super::receipt::compute_receipt_digest;
use vb_core::manual_gate::{
    ApprovalReceipt, ApproverId, AuthorizationInput, AuthorizationKind, AuthorizationRefusal,
    GateDecision, GateDecisionInput, GateOutcome, GateOutcomeRecord, ManualGate, RiskClass,
    SeparationOfDuties, authorize,
};

fn reason_present(reason: &Option<String>) -> bool {
    reason.as_ref().is_some_and(|text| !text.trim().is_empty())
}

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

fn decision_record(context: GateRecordContext<'_>, input: &GateDecisionInput) -> GateOutcomeRecord {
    let gate = context.gate;
    GateOutcomeRecord {
        gate: gate.id,
        run: gate.run,
        action: gate.action,
        decision: Some(input.decision),
        outcome: GateOutcome::from_decision(input.decision),
        approver: Some(input.approver.clone()),
        approver_role: Some(input.approver_role.clone()),
        requester: context.requester.clone(),
        reason: input.reason.clone(),
        evidence_shown: input.evidence_shown,
        evidence_bundle_digest: gate.evidence_bundle_digest,
        prompt_digest: gate.prompt_digest,
        escalation_policy_digest: gate.escalation_policy_digest,
        delegated_to: None,
        break_glass: false,
        break_glass_justification: None,
        opened_at_ms: context.opened_at_ms,
        decided_at_ms: context.decided_at_ms,
        receipt: None,
    }
}

struct GateRecordContext<'a> {
    gate: &'a ManualGate,
    requester: &'a ApproverId,
    opened_at_ms: u64,
    decided_at_ms: u64,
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

/// The one authorization rule shared with receipt verification; see `vb_core` `authorize`.
fn authorize_decision(
    gate: &ManualGate,
    requester: &ApproverId,
    input: &GateDecisionInput,
) -> Result<(), GateError> {
    authorize(authorization_input(gate, requester, input))
        .map_err(|refusal| refusal_error(gate, input, refusal))
}

fn refusal_error(
    gate: &ManualGate,
    input: &GateDecisionInput,
    refusal: AuthorizationRefusal,
) -> GateError {
    match refusal {
        AuthorizationRefusal::WrongRole => GateError::WrongRole {
            required: gate.required_role.name().to_string(),
            actual: input.approver_role.name().to_string(),
        },
        AuthorizationRefusal::ReasonRequired => GateError::ReasonRequired,
        AuthorizationRefusal::EvidenceNotShown => GateError::EvidenceNotShown,
        AuthorizationRefusal::SeparationOfDutiesViolation => GateError::SeparationOfDutiesViolation,
        AuthorizationRefusal::BreakGlassNotAllowed => GateError::BreakGlassNotAllowed,
        AuthorizationRefusal::BreakGlassJustificationRequired => {
            GateError::BreakGlassJustificationRequired
        }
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

fn apply_approval(
    gate: &ManualGate,
    requester: &ApproverId,
    input: &GateDecisionInput,
    record: &mut GateOutcomeRecord,
) -> Result<(), GateError> {
    authorize_decision(gate, requester, input)?;
    record.receipt = approval_receipt(gate, input, GateDecision::Approve)?;
    Ok(())
}

fn approval_receipt(
    gate: &ManualGate,
    input: &GateDecisionInput,
    decision: GateDecision,
) -> Result<Option<ApprovalReceipt>, GateError> {
    let digest = compute_receipt_digest(
        gate.id.get(),
        gate.run,
        decision,
        &input.approver,
        gate.evidence_bundle_digest,
        gate.prompt_digest,
        input.decided_at_ms,
    )?;
    Ok(ApprovalReceipt::bind(
        gate.id,
        gate.run,
        decision,
        input.approver.clone(),
        gate.evidence_bundle_digest,
        gate.prompt_digest,
        input.decided_at_ms,
        digest,
    ))
}

fn apply_delegation(
    gate: &ManualGate,
    requester: &ApproverId,
    input: &GateDecisionInput,
    record: &mut GateOutcomeRecord,
) -> Result<(), GateError> {
    authorize_decision(gate, requester, input)?;
    let target = input
        .delegated_to
        .clone()
        .ok_or(GateError::DelegateTargetMissing)?;
    if !target.is_valid() {
        return Err(GateError::InvalidApprover);
    }
    if target == input.approver {
        return Err(GateError::DelegateTargetIsApprover);
    }
    record.delegated_to = Some(target);
    Ok(())
}

fn apply_break_glass(
    gate: &ManualGate,
    requester: &ApproverId,
    input: &GateDecisionInput,
    record: &mut GateOutcomeRecord,
) -> Result<(), GateError> {
    authorize_decision(gate, requester, input)?;
    record.break_glass = true;
    record.break_glass_justification = input.break_glass_justification.clone();
    record.receipt = approval_receipt(gate, input, GateDecision::BreakGlass)?;
    Ok(())
}

fn validate_decision_record(record: GateOutcomeRecord) -> Result<GateOutcomeRecord, GateError> {
    if !record.is_structurally_valid() {
        return Err(GateError::InvalidRecord);
    }
    Ok(record)
}

fn timeout_record(context: GateRecordContext<'_>) -> GateOutcomeRecord {
    let gate = context.gate;
    GateOutcomeRecord {
        gate: gate.id,
        run: gate.run,
        action: gate.action,
        decision: None,
        outcome: GateOutcome::Escalated,
        approver: None,
        approver_role: None,
        requester: context.requester.clone(),
        reason: None,
        evidence_shown: false,
        evidence_bundle_digest: gate.evidence_bundle_digest,
        prompt_digest: gate.prompt_digest,
        escalation_policy_digest: gate.escalation_policy_digest,
        delegated_to: None,
        break_glass: false,
        break_glass_justification: None,
        opened_at_ms: context.opened_at_ms,
        decided_at_ms: context.decided_at_ms,
        receipt: None,
    }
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
