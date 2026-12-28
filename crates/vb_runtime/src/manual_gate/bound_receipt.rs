#![forbid(unsafe_code)]

use super::errors::GateError;
use super::receipt::verify_receipt;
use vb_core::manual_gate::{
    AuthorizationInput, AuthorizationKind, BoundApprovalReceipt, BoundManualGate, GateDecision,
    GateDigest, OperatorTrust, RiskClass, SeparationOfDuties, authorize,
};

pub fn compute_bound_receipt_digest(
    receipt: &BoundApprovalReceipt,
) -> Result<GateDigest, GateError> {
    let mut hasher = blake3::Hasher::new();
    hasher.update(b"vb-gate-receipt-v2");
    hasher.update(&receipt.receipt.gate.get().to_le_bytes());
    hasher.update(&receipt.receipt.run.get().to_le_bytes());
    hasher.update(&receipt.action.get().to_le_bytes());
    hasher.update(&[decision_byte(receipt.receipt.decision)]);
    hasher.update(&[risk_byte(receipt.risk)]);
    hasher.update(&[separation_byte(receipt.separation)]);
    update_text(&mut hasher, receipt.receipt.approver.value())?;
    update_text(&mut hasher, receipt.approver_role.name())?;
    update_text(&mut hasher, receipt.requester.value())?;
    hasher.update(&receipt.receipt.evidence_bundle_digest.as_bytes());
    hasher.update(&receipt.receipt.prompt_digest.as_bytes());
    hasher.update(&receipt.binding.artifact_digest.as_bytes());
    hasher.update(&receipt.binding.policy_digest.as_bytes());
    hasher.update(&receipt.binding.input_digest.as_bytes());
    hasher.update(&receipt.binding.attempt.to_le_bytes());
    hasher.update(&receipt.opening_seq.get().to_le_bytes());
    hasher.update(&[trust_byte(receipt.operator_trust)]);
    hasher.update(&receipt.receipt.decided_at_ms.to_le_bytes());
    Ok(GateDigest::from_bytes(*hasher.finalize().as_bytes()))
}

fn update_text(hasher: &mut blake3::Hasher, text: &str) -> Result<(), GateError> {
    let len = u64::try_from(text.len()).map_err(|_| GateError::ReceiptDigestEncoding)?;
    hasher.update(&len.to_le_bytes());
    hasher.update(text.as_bytes());
    Ok(())
}

const fn decision_byte(decision: GateDecision) -> u8 {
    match decision {
        GateDecision::Approve => 0,
        GateDecision::Deny => 1,
        GateDecision::RequestMoreEvidence => 2,
        GateDecision::Delegate => 3,
        GateDecision::BreakGlass => 4,
    }
}

const fn risk_byte(risk: RiskClass) -> u8 {
    match risk {
        RiskClass::Low => 0,
        RiskClass::Medium => 1,
        RiskClass::High => 2,
    }
}

const fn separation_byte(separation: SeparationOfDuties) -> u8 {
    match separation {
        SeparationOfDuties::Disabled => 0,
        SeparationOfDuties::DistinctFromRequester => 1,
    }
}

const fn trust_byte(trust: OperatorTrust) -> u8 {
    match trust {
        OperatorTrust::LocalSocketClaim => 0,
        OperatorTrust::InProcessCaller => 1,
    }
}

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

pub fn verify_bound_receipt(
    receipt: &BoundApprovalReceipt,
    gate: &BoundManualGate,
) -> Result<bool, GateError> {
    if !super::receipt_check::bound(
        gate.is_structurally_valid(),
        receipt.action == gate.gate.action,
        receipt.approver_role.is_valid() && receipt.requester.is_valid(),
        receipt_respects_gate_policy(receipt, gate),
        receipt.risk == gate.gate.risk,
        receipt.separation == gate.gate.separation_of_duties,
        receipt.binding == gate.binding,
    ) || !verify_receipt(&receipt.receipt, &gate.gate)?
    {
        return Ok(false);
    }
    Ok(compute_bound_receipt_digest(receipt)? == receipt.digest)
}

#[cfg(test)]
proptest::proptest! {
    #[test]
    fn slice_d_text_frame(text in ".{0,160}") {
        let mut stream = blake3::Hasher::new();
        update_text(&mut stream, &text)?;
        let mut bytes = u64::try_from(text.len())?.to_le_bytes().to_vec();
        bytes.extend(text.bytes());
        proptest::prop_assert_eq!(stream.finalize(), blake3::hash(&bytes));
    }
}
