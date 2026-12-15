use super::*;
use crate::ids::RunId;

#[test]
fn approver_text_validation_rejects_whitespace_only() {
    assert!(ApproverRole::new(String::from("   ")).is_none());
    assert!(ApproverRole::new(String::from("\t\n")).is_none());
    assert!(ApproverId::new(String::from("   ")).is_none());
    assert!(ApproverId::new(String::from("\r\n\t")).is_none());
    assert!(
        !(ApproverRole {
            name: String::from("   "),
        })
        .is_valid()
    );
    assert!(
        !(ApproverId {
            value: String::from(" \t "),
        })
        .is_valid()
    );
}

#[test]
fn receipt_bind_rejects_zero_ids_invalid_approver_and_zero_digest() {
    let valid_approver = ApproverId {
        value: String::from("alice"),
    };
    assert!(
        ApprovalReceipt::bind(
            GateId::new(0),
            RunId::new(3),
            GateDecision::Approve,
            valid_approver.clone(),
            digest(1),
            digest(2),
            100,
            digest(4),
        )
        .is_none()
    );
    assert!(
        ApprovalReceipt::bind(
            GateId::new(7),
            RunId::new(0),
            GateDecision::Approve,
            valid_approver.clone(),
            digest(1),
            digest(2),
            100,
            digest(4),
        )
        .is_none()
    );
    assert!(
        ApprovalReceipt::bind(
            GateId::new(7),
            RunId::new(3),
            GateDecision::Approve,
            ApproverId {
                value: String::from("   "),
            },
            digest(1),
            digest(2),
            100,
            digest(4),
        )
        .is_none()
    );
    assert!(
        ApprovalReceipt::bind(
            GateId::new(7),
            RunId::new(3),
            GateDecision::Approve,
            valid_approver,
            digest(1),
            digest(2),
            100,
            GateDigest::ZERO,
        )
        .is_none()
    );
}

#[test]
fn record_structural_validation_rejects_blank_fields_and_mismatched_receipt() -> Result<(), String>
{
    let gate = gate()?;
    let alice = ApproverId {
        value: String::from("alice"),
    };
    let bob = ApproverId {
        value: String::from("bob"),
    };
    let deploy_role = ApproverRole {
        name: String::from("deploy-approver"),
    };
    let receipt = ApprovalReceipt::bind(
        gate.id,
        gate.run,
        GateDecision::Approve,
        alice.clone(),
        gate.evidence_bundle_digest,
        gate.prompt_digest,
        100,
        digest(4),
    );
    let record = GateOutcomeRecord {
        gate: gate.id,
        run: gate.run,
        action: gate.action,
        decision: Some(GateDecision::Approve),
        outcome: GateOutcome::Approved,
        approver: Some(alice.clone()),
        approver_role: Some(deploy_role.clone()),
        requester: bob.clone(),
        reason: Some(String::from("checked")),
        evidence_shown: true,
        evidence_bundle_digest: gate.evidence_bundle_digest,
        prompt_digest: gate.prompt_digest,
        escalation_policy_digest: gate.escalation_policy_digest,
        delegated_to: None,
        break_glass: false,
        break_glass_justification: None,
        opened_at_ms: 0,
        decided_at_ms: 100,
        receipt,
    };
    check_condition!(record.is_structurally_valid());

    let mut zero_gate = record.clone();
    zero_gate.gate = GateId::new(0);
    check_condition!(!zero_gate.is_structurally_valid());

    let mut blank_requester = record.clone();
    blank_requester.requester = ApproverId {
        value: String::from("   "),
    };
    check_condition!(!blank_requester.is_structurally_valid());

    let mut blank_approver = record.clone();
    blank_approver.approver = Some(ApproverId {
        value: String::from(" "),
    });
    check_condition!(!blank_approver.is_structurally_valid());

    let mut mismatched_receipt = record.clone();
    if let Some(ref mut r) = mismatched_receipt.receipt {
        r.approver = ApproverId {
            value: String::from("mallory"),
        };
    }
    check_condition!(!mismatched_receipt.is_structurally_valid());

    let mut zero_receipt_digest = record.clone();
    if let Some(ref mut r) = zero_receipt_digest.receipt {
        r.digest = GateDigest::ZERO;
    }
    check_condition!(!zero_receipt_digest.is_structurally_valid());

    let bg_receipt = ApprovalReceipt::bind(
        gate.id,
        gate.run,
        GateDecision::BreakGlass,
        alice,
        gate.evidence_bundle_digest,
        gate.prompt_digest,
        100,
        digest(5),
    );
    let blank_bg = GateOutcomeRecord {
        decision: Some(GateDecision::BreakGlass),
        outcome: GateOutcome::BreakGlassApproved,
        break_glass: true,
        break_glass_justification: Some(String::from("  \t ")),
        receipt: bg_receipt,
        ..record
    };
    check_condition!(!blank_bg.is_structurally_valid());
    Ok(())
}

#[test]
fn bound_record_rejects_zero_receipt_digest_and_risk_separation_mismatch() -> Result<(), String> {
    let g = gate()?;
    let binding = GateBinding {
        artifact_digest: digest(10),
        policy_digest: digest(11),
        input_digest: digest(12),
        attempt: 1,
    };
    let bound_gate = BoundManualGate {
        gate: g.clone(),
        binding,
    };
    let alice = ApproverId {
        value: String::from("alice"),
    };
    let bob = ApproverId {
        value: String::from("bob"),
    };
    let deploy_role = ApproverRole {
        name: String::from("deploy-approver"),
    };
    let v1_receipt = ApprovalReceipt {
        gate: g.id,
        run: g.run,
        decision: GateDecision::Approve,
        approver: alice.clone(),
        evidence_bundle_digest: g.evidence_bundle_digest,
        prompt_digest: g.prompt_digest,
        decided_at_ms: 100,
        digest: digest(4),
    };
    let bound_receipt = BoundApprovalReceipt {
        receipt: v1_receipt.clone(),
        action: g.action,
        requester: bob.clone(),
        approver_role: deploy_role.clone(),
        risk: g.risk,
        separation: g.separation_of_duties,
        binding,
        opening_seq: OpeningSeq::new(1),
        operator_trust: OperatorTrust::InProcessCaller,
        digest: digest(6),
    };
    let bound_record = BoundGateOutcomeRecord {
        record: GateOutcomeRecord {
            gate: g.id,
            run: g.run,
            action: g.action,
            decision: Some(GateDecision::Approve),
            outcome: GateOutcome::Approved,
            approver: Some(alice),
            approver_role: Some(deploy_role),
            requester: bob,
            reason: Some(String::from("checked")),
            evidence_shown: true,
            evidence_bundle_digest: g.evidence_bundle_digest,
            prompt_digest: g.prompt_digest,
            escalation_policy_digest: g.escalation_policy_digest,
            delegated_to: None,
            break_glass: false,
            break_glass_justification: None,
            opened_at_ms: 0,
            decided_at_ms: 100,
            receipt: Some(v1_receipt),
        },
        binding,
        opening_seq: OpeningSeq::new(1),
        operator_trust: Some(OperatorTrust::InProcessCaller),
        bound_receipt: Some(bound_receipt),
    };
    check_condition!(bound_record.is_structurally_valid());
    check_condition!(bound_record.matches_bound_gate(&bound_gate));

    let mut zero_digest = bound_record.clone();
    if let Some(ref mut br) = zero_digest.bound_receipt {
        br.digest = GateDigest::ZERO;
    }
    check_condition!(!zero_digest.is_structurally_valid());

    let mut wrong_risk = bound_record.clone();
    if let Some(ref mut br) = wrong_risk.bound_receipt {
        br.risk = RiskClass::Low;
    }
    check_condition!(!wrong_risk.matches_bound_gate(&bound_gate));

    let mut wrong_sep = bound_record;
    if let Some(ref mut br) = wrong_sep.bound_receipt {
        br.separation = SeparationOfDuties::Disabled;
    }
    check_condition!(!wrong_sep.matches_bound_gate(&bound_gate));
    Ok(())
}
