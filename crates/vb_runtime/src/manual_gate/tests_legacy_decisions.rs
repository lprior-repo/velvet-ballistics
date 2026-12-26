#[test]
fn approve_happy_path_yields_receipt_bound_to_gate() -> proptest::test_runner::TestCaseResult {
    let gate = gate()?;
    let record = evaluate_decision(&gate, 0, &person("bob")?, &input(GateDecision::Approve)?)?;
    proptest::prop_assert_eq!(record.outcome, GateOutcome::Approved);
    proptest::prop_assert_eq!(record.decision, Some(GateDecision::Approve));
    let receipt = record
        .receipt
        .as_ref()
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("expected a value"))?;
    proptest::prop_assert_eq!(receipt.gate, gate.id);
    proptest::prop_assert_eq!(receipt.run, gate.run);
    proptest::prop_assert_eq!(receipt.evidence_bundle_digest, gate.evidence_bundle_digest);
    proptest::prop_assert_eq!(receipt.prompt_digest, gate.prompt_digest);
    proptest::prop_assert!(verify_receipt(receipt, &gate)?);
    proptest::prop_assert!(record.is_structurally_valid());
    proptest::prop_assert!(record.matches_gate(&gate));
    Ok(())
}

#[test]
fn deny_and_more_evidence_carry_no_receipt() -> proptest::test_runner::TestCaseResult {
    let gate = gate()?;
    for (decision, outcome) in [
        (GateDecision::Deny, GateOutcome::Denied),
        (
            GateDecision::RequestMoreEvidence,
            GateOutcome::MoreEvidenceRequested,
        ),
    ] {
        let record = evaluate_decision(&gate, 0, &person("bob")?, &input(decision)?)?;
        proptest::prop_assert_eq!(record.outcome, outcome);
        proptest::prop_assert_eq!(record.receipt.as_ref(), None);
        proptest::prop_assert!(record.is_structurally_valid());
    }
    Ok(())
}

#[test]
fn wrong_role_is_rejected() -> proptest::test_runner::TestCaseResult {
    let gate = gate()?;
    let mut bad = input(GateDecision::Approve)?;
    bad.approver_role = ApproverRole::new("viewer".to_string())
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("expected a value"))?;
    let err = evaluate_decision(&gate, 0, &person("bob")?, &bad)
        .err()
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("expected error"))?;
    proptest::prop_assert!(
        matches!(err, GateError::WrongRole { .. }),
        "assertion failed: {}",
        stringify!(matches!(err, GateError::WrongRole { .. }))
    );
    Ok(())
}

#[test]
fn separation_of_duties_rejects_self_approval_for_high_risk()
-> proptest::test_runner::TestCaseResult {
    let gate = gate()?;
    let mut bad = input(GateDecision::Approve)?;
    bad.approver = person("bob")?;
    let err = evaluate_decision(&gate, 0, &person("bob")?, &bad)
        .err()
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("expected error"))?;
    proptest::prop_assert_eq!(err, GateError::SeparationOfDutiesViolation);
    Ok(())
}

#[test]
fn separation_rule_extends_to_low_risk_when_gate_requires_it()
-> proptest::test_runner::TestCaseResult {
    let mut gate = gate()?;
    gate.risk = RiskClass::Low;
    let mut bad = input(GateDecision::Approve)?;
    bad.approver = person("bob")?;
    let err = evaluate_decision(&gate, 0, &person("bob")?, &bad)
        .err()
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("expected error"))?;
    proptest::prop_assert_eq!(err, GateError::SeparationOfDutiesViolation);

    gate.separation_of_duties = SeparationOfDuties::Disabled;
    let ok = evaluate_decision(&gate, 0, &person("bob")?, &input(GateDecision::Approve)?)?;
    proptest::prop_assert_eq!(ok.outcome, GateOutcome::Approved);
    Ok(())
}

#[test]
fn evidence_digest_mismatch_is_rejected() -> proptest::test_runner::TestCaseResult {
    let gate = gate()?;
    let mut bad = input(GateDecision::Approve)?;
    bad.evidence_bundle_digest = digest(99);
    let err = evaluate_decision(&gate, 0, &person("bob")?, &bad)
        .err()
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("expected error"))?;
    proptest::prop_assert_eq!(err, GateError::EvidenceDigestMismatch);
    Ok(())
}

#[test]
fn evidence_not_shown_blocks_high_risk_non_compensatable_approval()
-> proptest::test_runner::TestCaseResult {
    let gate = gate()?;
    let mut bad = input(GateDecision::Approve)?;
    bad.evidence_shown = false;
    let err = evaluate_decision(&gate, 0, &person("bob")?, &bad)
        .err()
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("expected error"))?;
    proptest::prop_assert_eq!(err, GateError::EvidenceNotShown);

    let mut compensatable = gate.clone();
    compensatable.compensatable = true;
    let ok = evaluate_decision(&compensatable, 0, &person("bob")?, &bad)?;
    proptest::prop_assert_eq!(ok.outcome, GateOutcome::Approved);
    Ok(())
}

#[test]
fn approval_reason_required_is_enforced() -> proptest::test_runner::TestCaseResult {
    let gate = gate()?;
    let mut bad = input(GateDecision::Approve)?;
    bad.reason = Some("   ".to_string());
    let err = evaluate_decision(&gate, 0, &person("bob")?, &bad)
        .err()
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("expected error"))?;
    proptest::prop_assert_eq!(err, GateError::ReasonRequired);
    bad.reason = None;
    let err = evaluate_decision(&gate, 0, &person("bob")?, &bad)
        .err()
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("expected error"))?;
    proptest::prop_assert_eq!(err, GateError::ReasonRequired);
    Ok(())
}

#[test]
fn delegate_requires_target_distinct_from_approver() -> proptest::test_runner::TestCaseResult {
    let gate = gate()?;
    let missing = input(GateDecision::Delegate)?;
    let err = evaluate_decision(&gate, 0, &person("bob")?, &missing)
        .err()
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("expected error"))?;
    proptest::prop_assert_eq!(err, GateError::DelegateTargetMissing);

    let mut self_target = input(GateDecision::Delegate)?;
    self_target.delegated_to = Some(person("alice")?);
    let err = evaluate_decision(&gate, 0, &person("bob")?, &self_target)
        .err()
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("expected error"))?;
    proptest::prop_assert_eq!(err, GateError::DelegateTargetIsApprover);

    let mut ok_input = input(GateDecision::Delegate)?;
    ok_input.delegated_to = Some(person("carol")?);
    let record = evaluate_decision(&gate, 0, &person("bob")?, &ok_input)?;
    proptest::prop_assert_eq!(record.outcome, GateOutcome::Delegated);
    proptest::prop_assert_eq!(record.delegated_to, Some(person("carol")?));
    proptest::prop_assert_eq!(record.receipt.as_ref(), None);
    Ok(())
}

#[test]
fn break_glass_requires_permission_and_justification_and_audits()
-> proptest::test_runner::TestCaseResult {
    let gate = gate()?;
    let mut no_justification = input(GateDecision::BreakGlass)?;
    let err = evaluate_decision(&gate, 0, &person("bob")?, &no_justification)
        .err()
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("expected error"))?;
    proptest::prop_assert_eq!(err, GateError::BreakGlassJustificationRequired);

    no_justification.break_glass_justification = Some("prod is down".to_string());
    no_justification.approver_role = ApproverRole::new("viewer".to_string())
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("expected a value"))?;
    let record = evaluate_decision(&gate, 0, &person("bob")?, &no_justification)?;
    proptest::prop_assert_eq!(record.outcome, GateOutcome::BreakGlassApproved);
    proptest::prop_assert!(record.break_glass);
    proptest::prop_assert_eq!(
        record.break_glass_justification,
        Some("prod is down".to_string())
    );
    let receipt = record.receipt.as_ref().ok_or_else(|| {
        proptest::test_runner::TestCaseError::fail("break-glass approval missing receipt")
    })?;
    proptest::prop_assert_eq!(receipt.decision, GateDecision::BreakGlass);
    proptest::prop_assert!(verify_receipt(receipt, &gate)?);

    let mut disallowed = gate.clone();
    disallowed.break_glass_allowed = false;
    let err = evaluate_decision(&disallowed, 0, &person("bob")?, &no_justification)
        .err()
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("expected error"))?;
    proptest::prop_assert_eq!(err, GateError::BreakGlassNotAllowed);
    Ok(())
}

#[test]
fn break_glass_still_enforces_separation_for_high_risk() -> proptest::test_runner::TestCaseResult {
    let gate = gate()?;
    let mut bad = input(GateDecision::BreakGlass)?;
    bad.break_glass_justification = Some("prod is down".to_string());
    bad.approver = person("bob")?;
    let err = evaluate_decision(&gate, 0, &person("bob")?, &bad)
        .err()
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("expected error"))?;
    proptest::prop_assert_eq!(err, GateError::SeparationOfDutiesViolation);
    Ok(())
}

#[test]
fn decision_after_deadline_is_rejected_and_timeout_escalates()
-> proptest::test_runner::TestCaseResult {
    let gate = gate()?;
    let mut late = input(GateDecision::Approve)?;
    late.decided_at_ms = 1_001;
    let err = evaluate_decision(&gate, 0, &person("bob")?, &late)
        .err()
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("expected error"))?;
    proptest::prop_assert!(
        matches!(err, GateError::DecisionAfterTimeout { .. }),
        "assertion failed: {}",
        stringify!(matches!(err, GateError::DecisionAfterTimeout { .. }))
    );

    late.decided_at_ms = 1_000;
    let at_deadline = evaluate_decision(&gate, 0, &person("bob")?, &late)?;
    proptest::prop_assert_eq!(at_deadline.outcome, GateOutcome::Approved);

    let err = evaluate_timeout(&gate, &person("bob")?, 0, 1_000)
        .err()
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("expected error"))?;
    proptest::prop_assert_eq!(err, GateError::NotTimedOut);

    let record = evaluate_timeout(&gate, &person("bob")?, 0, 1_001)?;
    proptest::prop_assert_eq!(record.outcome, GateOutcome::Escalated);
    proptest::prop_assert_eq!(record.decision, None);
    proptest::prop_assert_eq!(record.receipt.as_ref(), None);
    proptest::prop_assert_eq!(
        record.escalation_policy_digest,
        gate.escalation_policy_digest
    );
    proptest::prop_assert!(record.is_structurally_valid());
    Ok(())
}

#[test]
fn receipt_digest_is_deterministic_and_sensitive() -> proptest::test_runner::TestCaseResult {
    let gate = gate()?;
    let first = compute_receipt_digest(
        gate.id.get(),
        gate.run,
        GateDecision::Approve,
        &person("alice")?,
        gate.evidence_bundle_digest,
        gate.prompt_digest,
        500,
    )?;
    let again = compute_receipt_digest(
        gate.id.get(),
        gate.run,
        GateDecision::Approve,
        &person("alice")?,
        gate.evidence_bundle_digest,
        gate.prompt_digest,
        500,
    )?;
    proptest::prop_assert_eq!(first, again);
    let changed_evidence = compute_receipt_digest(
        gate.id.get(),
        gate.run,
        GateDecision::Approve,
        &person("alice")?,
        digest(99),
        gate.prompt_digest,
        500,
    )?;
    proptest::prop_assert_ne!(first, changed_evidence);
    let changed_time = compute_receipt_digest(
        gate.id.get(),
        gate.run,
        GateDecision::Approve,
        &person("alice")?,
        gate.evidence_bundle_digest,
        gate.prompt_digest,
        501,
    )?;
    proptest::prop_assert_ne!(first, changed_time);
    Ok(())
}

#[test]
fn receipt_verification_fails_on_tampered_digest() -> proptest::test_runner::TestCaseResult {
    let gate = gate()?;
    let record = evaluate_decision(&gate, 0, &person("bob")?, &input(GateDecision::Approve)?)?;
    let mut receipt = record
        .receipt
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("expected a value"))?;
    proptest::prop_assert!(verify_receipt(&receipt, &gate)?);
    receipt.digest = digest(77);
    proptest::prop_assert!(!verify_receipt(&receipt, &gate)?);
    receipt.digest = compute_receipt_digest(
        gate.id.get(),
        gate.run,
        GateDecision::Approve,
        &receipt.approver,
        digest(99),
        gate.prompt_digest,
        receipt.decided_at_ms,
    )?;
    receipt.evidence_bundle_digest = digest(99);
    proptest::prop_assert!(!verify_receipt(&receipt, &gate)?);
    Ok(())
}

#[test]
fn requester_cannot_break_glass_own_low_or_medium_gate_when_separation_applies()
-> proptest::test_runner::TestCaseResult {
    for risk in [RiskClass::Low, RiskClass::Medium] {
        let mut gate = gate()?;
        gate.risk = risk;
        let mut own = input(GateDecision::BreakGlass)?;
        own.break_glass_justification = Some("prod is down".to_string());
        own.approver = person("bob")?;
        let err = evaluate_decision(&gate, 0, &person("bob")?, &own)
            .err()
            .ok_or_else(|| proptest::test_runner::TestCaseError::fail("expected error"))?;
        proptest::prop_assert_eq!(err, GateError::SeparationOfDutiesViolation);
    }
    Ok(())
}

#[test]
fn requester_may_break_glass_own_low_risk_gate_when_separation_is_disabled()
-> proptest::test_runner::TestCaseResult {
    let mut gate = gate()?;
    gate.risk = RiskClass::Low;
    gate.separation_of_duties = SeparationOfDuties::Disabled;
    let mut own = input(GateDecision::BreakGlass)?;
    own.break_glass_justification = Some("prod is down".to_string());
    own.approver = person("bob")?;
    let record = evaluate_decision(&gate, 0, &person("bob")?, &own)?;
    proptest::prop_assert_eq!(record.outcome, GateOutcome::BreakGlassApproved);
    Ok(())
}
