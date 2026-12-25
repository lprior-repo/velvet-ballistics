// Replays every row of specs/tla/GateAuthorization.tla through the production
// kernel, legacy evaluation, bound evaluation and bound receipt verification.
use vb_core::manual_gate::{
    AuthorizationInput, AuthorizationKind, AuthorizationRefusal, BoundApprovalReceipt, authorize,
};

const AUTHORIZATION_ROWS: &str = include_str!("../../tests/fixtures/gate_authorization.txt");

struct AuthorizationRow {
    decision: GateDecision,
    risk: RiskClass,
    separation: SeparationOfDuties,
    compensatable: bool,
    requester_is_approver: bool,
    role_matches: bool,
    break_glass_allowed: bool,
    has_justification: bool,
    evidence_shown: bool,
    has_reason: bool,
    reason_required: bool,
    outcome: String,
}

fn parse_bits(field: &str) -> Result<Vec<bool>, String> {
    field
        .chars()
        .map(|bit| match bit {
            '1' => Ok(true),
            '0' => Ok(false),
            other => Err(format!("unexpected bit {other}")),
        })
        .collect()
}

fn parse_decision(field: &str) -> Result<GateDecision, String> {
    match field {
        "Approve" => Ok(GateDecision::Approve),
        "Deny" => Ok(GateDecision::Deny),
        "RequestMoreEvidence" => Ok(GateDecision::RequestMoreEvidence),
        "Delegate" => Ok(GateDecision::Delegate),
        "BreakGlass" => Ok(GateDecision::BreakGlass),
        other => Err(format!("unexpected decision {other}")),
    }
}

fn parse_risk(field: &str) -> Result<RiskClass, String> {
    match field {
        "Low" => Ok(RiskClass::Low),
        "Medium" => Ok(RiskClass::Medium),
        "High" => Ok(RiskClass::High),
        other => Err(format!("unexpected risk {other}")),
    }
}

fn parse_separation(field: &str) -> Result<SeparationOfDuties, String> {
    match field {
        "Disabled" => Ok(SeparationOfDuties::Disabled),
        "Distinct" => Ok(SeparationOfDuties::DistinctFromRequester),
        other => Err(format!("unexpected separation {other}")),
    }
}

fn parse_row(line: &str) -> Result<AuthorizationRow, String> {
    let fields: Vec<&str> = line.split('|').collect();
    let [decision, risk, separation, first, second, third, outcome] = fields.as_slice() else {
        return Err(format!("malformed row {line}"));
    };
    let bits: Vec<bool> = [first, second, third]
        .iter()
        .map(|field| parse_bits(field))
        .collect::<Result<Vec<Vec<bool>>, String>>()?
        .into_iter()
        .flatten()
        .collect();
    let [
        compensatable,
        requester_is_approver,
        role_matches,
        break_glass_allowed,
        has_justification,
        evidence_shown,
        has_reason,
        reason_required,
    ] = bits.as_slice()
    else {
        return Err(format!("malformed bits in {line}"));
    };
    Ok(AuthorizationRow {
        decision: parse_decision(decision)?,
        risk: parse_risk(risk)?,
        separation: parse_separation(separation)?,
        compensatable: *compensatable,
        requester_is_approver: *requester_is_approver,
        role_matches: *role_matches,
        break_glass_allowed: *break_glass_allowed,
        has_justification: *has_justification,
        evidence_shown: *evidence_shown,
        has_reason: *has_reason,
        reason_required: *reason_required,
        outcome: (*outcome).to_string(),
    })
}

fn kernel_kind(decision: GateDecision) -> AuthorizationKind {
    match decision {
        GateDecision::Approve => AuthorizationKind::Approve,
        GateDecision::BreakGlass => AuthorizationKind::BreakGlass,
        GateDecision::Deny | GateDecision::RequestMoreEvidence | GateDecision::Delegate => {
            AuthorizationKind::RoleOnly
        }
    }
}

const fn refusal_name(refusal: AuthorizationRefusal) -> &'static str {
    match refusal {
        AuthorizationRefusal::WrongRole => "WrongRole",
        AuthorizationRefusal::ReasonRequired => "ReasonRequired",
        AuthorizationRefusal::EvidenceNotShown => "EvidenceNotShown",
        AuthorizationRefusal::SeparationOfDutiesViolation => "SeparationOfDutiesViolation",
        AuthorizationRefusal::BreakGlassNotAllowed => "BreakGlassNotAllowed",
        AuthorizationRefusal::BreakGlassJustificationRequired => {
            "BreakGlassJustificationRequired"
        }
    }
}

fn gate_error_name(error: &GateError) -> Result<&'static str, String> {
    match error {
        GateError::WrongRole { .. } => Ok("WrongRole"),
        GateError::ReasonRequired => Ok("ReasonRequired"),
        GateError::EvidenceNotShown => Ok("EvidenceNotShown"),
        GateError::SeparationOfDutiesViolation => Ok("SeparationOfDutiesViolation"),
        GateError::BreakGlassNotAllowed => Ok("BreakGlassNotAllowed"),
        GateError::BreakGlassJustificationRequired => Ok("BreakGlassJustificationRequired"),
        other => Err(format!("unexpected evaluation error {other}")),
    }
}

fn row_role(value: &str) -> Result<ApproverRole, String> {
    ApproverRole::new(value.to_string()).ok_or_else(|| "role invalid".to_string())
}

fn row_person(value: &str) -> Result<ApproverId, String> {
    ApproverId::new(value.to_string()).ok_or_else(|| "approver invalid".to_string())
}

fn row_gate(row: &AuthorizationRow) -> Result<ManualGate, String> {
    Ok(ManualGate {
        id: GateId::new(7),
        run: RunId::new(3),
        action: ActionId::new(9),
        risk: row.risk,
        compensatable: row.compensatable,
        required_role: row_role("deploy-approver")?,
        separation_of_duties: row.separation,
        evidence_bundle_digest: digest(1),
        prompt_digest: digest(2),
        timeout_ms: 1_000,
        escalation_policy_digest: digest(3),
        break_glass_allowed: row.break_glass_allowed,
        approval_reason_required: row.reason_required,
    })
}

fn row_input(row: &AuthorizationRow) -> Result<GateDecisionInput, String> {
    let approver = if row.requester_is_approver {
        row_person("bob")?
    } else {
        row_person("alice")?
    };
    let approver_role = if row.role_matches {
        row_role("deploy-approver")?
    } else {
        row_role("viewer")?
    };
    Ok(GateDecisionInput {
        gate: GateId::new(7),
        decision: row.decision,
        approver,
        approver_role,
        requester: row_person("bob")?,
        reason: row.has_reason.then(|| "checked the rollout plan".to_string()),
        evidence_shown: row.evidence_shown,
        evidence_bundle_digest: digest(1),
        delegated_to: matches!(row.decision, GateDecision::Delegate)
            .then(|| row_person("carol"))
            .transpose()?,
        break_glass_justification: row.has_justification.then(|| "prod is down".to_string()),
        decided_at_ms: 500,
    })
}

fn replay_kernel(row: &AuthorizationRow) -> Result<(), String> {
    let input = AuthorizationInput {
        kind: kernel_kind(row.decision),
        high_risk: matches!(row.risk, RiskClass::High),
        separation_distinct: matches!(row.separation, SeparationOfDuties::DistinctFromRequester),
        requester_is_approver: row.requester_is_approver,
        role_matches: row.role_matches,
        break_glass_allowed: row.break_glass_allowed,
        has_justification: row.has_justification,
        evidence_shown: row.evidence_shown,
        evidence_required: matches!(row.risk, RiskClass::High) && !row.compensatable,
        has_reason: row.has_reason,
        reason_required: row.reason_required,
    };
    let got = match authorize(input) {
        Ok(()) => "Accept",
        Err(refusal) => refusal_name(refusal),
    };
    if got != row.outcome {
        return Err(format!("kernel gave {got}, TLC gave {}", row.outcome));
    }
    Ok(())
}

fn replay_evaluation(row: &AuthorizationRow) -> Result<(), String> {
    let gate = row_gate(row)?;
    let requester = row_person("bob")?;
    let input = row_input(row)?;
    match evaluate_decision(&gate, 0, &requester, &input) {
        Ok(record) => {
            if row.outcome != "Accept" || record.outcome != GateOutcome::from_decision(row.decision)
            {
                return Err(format!("evaluate accepted a {} row", row.outcome));
            }
        }
        Err(error) => {
            let name = gate_error_name(&error)?;
            if name != row.outcome {
                return Err(format!("evaluate gave {name}, TLC gave {}", row.outcome));
            }
        }
    }
    Ok(())
}

fn replay_bound_receipt(row: &AuthorizationRow) -> Result<(), String> {
    let gate = BoundManualGate {
        gate: row_gate(row)?,
        binding: GateBinding {
            artifact_digest: digest(4),
            policy_digest: digest(5),
            input_digest: digest(6),
            attempt: 1,
        },
    };
    let input = row_input(row)?;
    let requester = row_person("bob")?;
    let evaluated = evaluate_bound_decision(
        &gate,
        0,
        1,
        &requester,
        OperatorTrust::InProcessCaller,
        &input,
    );
    let record = match evaluated {
        Ok(record) => record,
        Err(error) => {
            let name = gate_error_name(&error)?;
            return if name == row.outcome {
                Ok(())
            } else {
                Err(format!("bound gave {name}, TLC gave {}", row.outcome))
            };
        }
    };
    if row.outcome != "Accept" {
        return Err(format!("bound evaluation accepted a {} row", row.outcome));
    }
    let Some(receipt) = record.bound_receipt else {
        return Ok(());
    };
    if !verify_bound_receipt(&receipt, &gate).map_err(|error| error.to_string())? {
        return Err("honest bound receipt does not verify".to_string());
    }
    replay_forged_requester(row, &gate, receipt)
}

// A receipt whose requester was rewritten to the approver is the self-approval that
// old code could record. It verifies only when the policy allows that decision.
fn replay_forged_requester(
    row: &AuthorizationRow,
    gate: &BoundManualGate,
    mut receipt: BoundApprovalReceipt,
) -> Result<(), String> {
    let separation_applies = matches!(row.risk, RiskClass::High)
        || matches!(row.separation, SeparationOfDuties::DistinctFromRequester);
    let policy_allows = match row.decision {
        GateDecision::Approve => row.role_matches && !separation_applies,
        GateDecision::BreakGlass => row.break_glass_allowed && !separation_applies,
        GateDecision::Deny | GateDecision::RequestMoreEvidence | GateDecision::Delegate => false,
    };
    receipt.requester = receipt.receipt.approver.clone();
    receipt.digest = compute_bound_receipt_digest(&receipt).map_err(|error| error.to_string())?;
    let verified = verify_bound_receipt(&receipt, gate).map_err(|error| error.to_string())?;
    if verified != policy_allows {
        return Err(format!(
            "forged self receipt verifies {verified}, policy says {policy_allows}"
        ));
    }
    Ok(())
}

#[test]
fn gate_authorization_replays_tlc_rows() -> Result<(), String> {
    let rows = AUTHORIZATION_ROWS
        .lines()
        .map(parse_row)
        .collect::<Result<Vec<AuthorizationRow>, String>>()?;
    if rows.len() != 7680 {
        return Err(format!("expected 7680 TLC rows, found {}", rows.len()));
    }
    for row in &rows {
        replay_kernel(row)?;
        replay_evaluation(row)?;
        replay_bound_receipt(row)?;
    }
    Ok(())
}
