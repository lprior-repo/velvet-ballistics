#[test]
fn reconstruct_open_gates_rejects_duplicate_open_and_invalid_gate()
-> proptest::test_runner::TestCaseResult {
    let gate = gate()?;
    let opened = gate_opened_event(
        gate.clone(),
        0,
        person("bob")?,
        vb_storage::EventSeq::new(1),
    );
    let again = gate_opened_event(
        gate.clone(),
        5,
        person("bob")?,
        vb_storage::EventSeq::new(2),
    );
    let Err(err) = reconstruct_open_gates(&[opened, again]) else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "invalid gate history was accepted",
        ));
    };
    proptest::prop_assert_eq!(err, GateError::ReplayDuplicateOpen { gate: 7 });

    let mut invalid = gate.clone();
    invalid.id = GateId::new(0);
    let bad = gate_opened_event(invalid, 0, person("bob")?, vb_storage::EventSeq::new(1));
    let Err(err) = reconstruct_open_gates(std::slice::from_ref(&bad)) else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "invalid gate history was accepted",
        ));
    };
    proptest::prop_assert_eq!(err, GateError::ReplayInvalidGate);

    let bad_requester = gate_opened_event(
        gate.clone(),
        0,
        ApproverId {
            value: String::new(),
        },
        vb_storage::EventSeq::new(1),
    );
    let Err(err) = reconstruct_open_gates(std::slice::from_ref(&bad_requester)) else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "invalid gate history was accepted",
        ));
    };
    proptest::prop_assert_eq!(err, GateError::ReplayInvalidGate);
    Ok(())
}

#[test]
fn reconstruct_open_gates_ignores_decisions_for_unknown_gates()
-> proptest::test_runner::TestCaseResult {
    let gate = gate()?;
    let denied = gate_decision_event(
        gate.run,
        vb_storage::EventSeq::new(1),
        evaluate_decision(&gate, 0, &person("bob")?, &input(GateDecision::Deny)?)?,
    );
    proptest::prop_assert!(
        reconstruct_open_gates(std::slice::from_ref(&denied))?.is_empty(),
        "a decision for a gate opened before the window is not an error"
    );

    let opened = gate_opened_event(
        gate.clone(),
        0,
        person("bob")?,
        vb_storage::EventSeq::new(1),
    );
    let denied = gate_decision_event(
        gate.run,
        vb_storage::EventSeq::new(2),
        evaluate_decision(&gate, 0, &person("bob")?, &input(GateDecision::Deny)?)?,
    );
    let reopened = gate_opened_event(
        gate.clone(),
        3_000,
        person("bob")?,
        vb_storage::EventSeq::new(3),
    );
    let open = reconstruct_open_gates(&[opened, denied, reopened])?;
    proptest::prop_assert_eq!(open.len(), 1);
    proptest::prop_assert_eq!(open[0].opened_at_ms, 3_000);
    Ok(())
}

#[test]
fn reconstruct_open_gates_rejects_invalid_decision_record() -> proptest::test_runner::TestCaseResult
{
    let gate = gate()?;
    let opened = gate_opened_event(
        gate.clone(),
        0,
        person("bob")?,
        vb_storage::EventSeq::new(1),
    );
    let mut denied = evaluate_decision(&gate, 0, &person("bob")?, &input(GateDecision::Deny)?)?;
    denied.receipt =
        evaluate_decision(&gate, 0, &person("bob")?, &input(GateDecision::Approve)?)?.receipt;
    proptest::prop_assert!(!denied.is_structurally_valid());
    let bad = gate_decision_event(gate.run, vb_storage::EventSeq::new(2), denied);
    let Err(err) = reconstruct_open_gates(&[opened, bad]) else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "invalid gate history was accepted",
        ));
    };
    proptest::prop_assert_eq!(err, GateError::InvalidRecord);
    Ok(())
}

#[test]
fn gate_id_mismatch_and_invalid_identities_are_rejected() -> proptest::test_runner::TestCaseResult {
    let gate = gate()?;
    let mut wrong_gate = input(GateDecision::Approve)?;
    wrong_gate.gate = GateId::new(8);
    let err = evaluate_decision(&gate, 0, &person("bob")?, &wrong_gate)
        .err()
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("expected error"))?;
    proptest::prop_assert!(
        matches!(err, GateError::GateIdMismatch { .. }),
        "assertion failed: {}",
        stringify!(matches!(err, GateError::GateIdMismatch { .. }))
    );

    let mut bad_approver = input(GateDecision::Approve)?;
    bad_approver.approver = ApproverId {
        value: String::new(),
    };
    let err = evaluate_decision(&gate, 0, &person("bob")?, &bad_approver)
        .err()
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("expected error"))?;
    proptest::prop_assert_eq!(err, GateError::InvalidApprover);
    Ok(())
}

#[test]
fn requester_spoofing_cannot_evade_separation_of_duties() -> proptest::test_runner::TestCaseResult {
    let gate = gate()?;
    let mut spoofed = input(GateDecision::Approve)?;
    spoofed.approver = person("bob")?;
    spoofed.requester = person("mallory")?;
    let err = evaluate_decision(&gate, 0, &person("bob")?, &spoofed)
        .err()
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("expected error"))?;
    proptest::prop_assert_eq!(err, GateError::RequesterMismatch);
    Ok(())
}

#[test]
fn break_glass_requires_evidence_display_for_high_risk_non_compensatable()
-> proptest::test_runner::TestCaseResult {
    let gate = gate()?;
    let mut input = input(GateDecision::BreakGlass)?;
    input.break_glass_justification = Some("prod is down".to_string());
    input.evidence_shown = false;
    let err = evaluate_decision(&gate, 0, &person("bob")?, &input)
        .err()
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("expected error"))?;
    proptest::prop_assert_eq!(err, GateError::EvidenceNotShown);

    input.evidence_shown = true;
    let record = evaluate_decision(&gate, 0, &person("bob")?, &input)?;
    proptest::prop_assert_eq!(record.outcome, GateOutcome::BreakGlassApproved);
    Ok(())
}

#[test]
fn replay_keeps_duplicate_legacy_approval_receipts_in_audit_history()
-> proptest::test_runner::TestCaseResult {
    let gate = gate()?;
    let approved = evaluate_decision(&gate, 0, &person("bob")?, &input(GateDecision::Approve)?)?;
    let events = vec![
        gate_decision_event(gate.run, vb_storage::EventSeq::new(1), approved.clone()),
        gate_decision_event(gate.run, vb_storage::EventSeq::new(2), approved),
    ];
    let history = replay_gate_history(&events)?;
    proptest::prop_assert_eq!(history.len(), 2);
    proptest::prop_assert_eq!(history[0].receipt_digest, history[1].receipt_digest);
    Ok(())
}

#[test]
fn reconstruct_preserves_legacy_requester_divergence() -> proptest::test_runner::TestCaseResult {
    let gate = gate()?;
    let opened = gate_opened_event(
        gate.clone(),
        0,
        person("bob")?,
        vb_storage::EventSeq::new(1),
    );
    let mut record = evaluate_decision(&gate, 0, &person("bob")?, &input(GateDecision::Deny)?)?;
    record.requester = person("mallory")?;
    proptest::prop_assert!(record.is_structurally_valid());
    let decision = gate_decision_event(gate.run, vb_storage::EventSeq::new(2), record);
    proptest::prop_assert_eq!(reconstruct_open_gates(&[opened, decision])?.len(), 0);
    Ok(())
}

#[test]
fn recovery_refuses_journaled_self_break_glass_on_low_risk_gate()
-> proptest::test_runner::TestCaseResult {
    let mut lax = gate()?;
    lax.risk = RiskClass::Low;
    lax.separation_of_duties = SeparationOfDuties::Disabled;
    let mut own = input(GateDecision::BreakGlass)?;
    own.break_glass_justification = Some("prod is down".to_string());
    own.approver = person("bob")?;
    let record = evaluate_decision(&lax, 0, &person("bob")?, &own)?;
    let mut strict = lax.clone();
    strict.separation_of_duties = SeparationOfDuties::DistinctFromRequester;
    let journal = vec![
        gate_opened_event(strict, 0, person("bob")?, vb_storage::EventSeq::new(1)),
        gate_decision_event(lax.run, vb_storage::EventSeq::new(2), record),
    ];
    let Err(err) = reconstruct_open_gates(&journal) else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "self break-glass was accepted on recovery",
        ));
    };
    proptest::prop_assert_eq!(err, GateError::ReplaySeparationViolation { gate: 7 });
    Ok(())
}

#[test]
fn recovery_refuses_legacy_receipt_whose_approver_changed_after_signing()
-> proptest::test_runner::TestCaseResult {
    let gate = gate()?;
    let opened = gate_opened_event(
        gate.clone(),
        0,
        person("bob")?,
        vb_storage::EventSeq::new(1),
    );
    let mut forged = evaluate_decision(&gate, 0, &person("bob")?, &input(GateDecision::Approve)?)?;
    forged.approver = Some(person("mallory")?);
    if let Some(receipt) = forged.receipt.as_mut() {
        receipt.approver = person("mallory")?;
    }
    proptest::prop_assert!(forged.is_structurally_valid());
    let decision = gate_decision_event(gate.run, vb_storage::EventSeq::new(2), forged);
    let Err(err) = reconstruct_open_gates(&[opened, decision]) else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "a forged legacy receipt closed the gate on recovery",
        ));
    };
    proptest::prop_assert_eq!(err, GateError::ReplayReceiptMismatch);
    Ok(())
}

#[test]
fn padded_public_identity_cannot_bypass_live_separation() -> proptest::test_runner::TestCaseResult {
    let gate = gate()?;
    let requester = person("bob")?;
    let mut submitted = input(GateDecision::Approve)?;
    submitted.approver.value = "bob ".into();
    let rejected = evaluate_decision(&gate, 0, &requester, &submitted);
    proptest::prop_assert_eq!(rejected, Err(GateError::InvalidApprover));
    submitted.approver = person("alice")?;
    submitted.approver_role.name.insert(0, ' ');
    let rejected = evaluate_decision(&gate, 0, &requester, &submitted);
    proptest::prop_assert_eq!(rejected, Err(GateError::InvalidRole));
    Ok(())
}

#[test]
fn legacy_escalation_rechecks_actual_timeout_without_human_authorization()
-> proptest::test_runner::TestCaseResult {
    let gate = gate()?;
    let requester = person("bob")?;
    let opening = gate_opened_event(
        gate.clone(),
        0,
        requester.clone(),
        vb_storage::EventSeq::new(1),
    );
    let mut record = evaluate_timeout(&gate, &requester, 0, 1001)?;
    let decision = gate_decision_event(gate.run, vb_storage::EventSeq::new(2), record.clone());
    proptest::prop_assert!(reconstruct_open_gates(&[opening.clone(), decision])?.is_empty());
    record.decided_at_ms = 1;
    let early = gate_decision_event(gate.run, vb_storage::EventSeq::new(2), record);
    let result = reconstruct_open_gates(&[opening, early]);
    proptest::prop_assert_eq!(result, Err(GateError::NotTimedOut));
    Ok(())
}

#[test]
fn recovered_approval_cannot_fall_back_to_role_only() -> proptest::test_runner::TestCaseResult {
    let gate = gate()?;
    let requester = person("bob")?;
    let opening = gate_opened_event(
        gate.clone(),
        0,
        requester.clone(),
        vb_storage::EventSeq::new(1),
    );
    let mut record = evaluate_decision(&gate, 0, &requester, &input(GateDecision::Approve)?)?;
    record.evidence_shown = false;
    let decision = gate_decision_event(gate.run, vb_storage::EventSeq::new(2), record);
    let result = reconstruct_open_gates(&[opening, decision]);
    proptest::prop_assert_eq!(result, Err(GateError::EvidenceNotShown));
    Ok(())
}
