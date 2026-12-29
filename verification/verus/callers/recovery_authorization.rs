const CALLS: [&str; 2] = [
    "recovery_authorization::recovery_authorization_kind",
    "recovery_authorization::authorize_recovered",
];

#[path = "crates/vb_runtime/src/manual_gate/replay.rs"]
mod pin_replay {
fn authorize_recovered_decision(
    gate: &ManualGate,
    requester: &ApproverId,
    record: &GateOutcomeRecord,
) -> Result<(), GateError> {
    let decision = record.decision.ok_or(GateError::InvalidRecord)?;
    super::recovery_authorization::authorize_recovered(
        decision,
        AuthorizationInput {
            kind: AuthorizationKind::RoleOnly,
            high_risk: matches!(gate.risk, RiskClass::High),
            separation_distinct: requires_distinct_approver(gate),
            requester_is_approver: record.approver.as_ref() == Some(requester),
            role_matches: record.approver_role.as_ref() == Some(&gate.required_role),
            break_glass_allowed: gate.break_glass_allowed,
            has_justification: has_text(record.break_glass_justification.as_deref()),
            evidence_shown: record.evidence_shown,
            evidence_required: gate.evidence_display_required(),
            has_reason: has_text(record.reason.as_deref()),
            reason_required: gate.approval_reason_required,
        },
    )
    .map_err(|refusal| recovery_refusal(gate, record, refusal))
}

fn requires_distinct_approver(gate: &ManualGate) -> bool {
    matches!(
        gate.separation_of_duties,
        SeparationOfDuties::DistinctFromRequester
    )
}

fn has_text(value: Option<&str>) -> bool {
    value.is_some_and(|text| !text.trim().is_empty())
}

fn recovery_refusal(
    gate: &ManualGate,
    record: &GateOutcomeRecord,
    refusal: AuthorizationRefusal,
) -> GateError {
    match refusal {
        AuthorizationRefusal::WrongRole => GateError::WrongRole {
            required: gate.required_role.name().to_string(),
            actual: record
                .approver_role
                .as_ref()
                .map_or_else(|| "<missing>".to_string(), |role| role.name().to_string()),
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
}
