#[test]
fn bound_approve_binds_binding_trust_and_v2_receipt() -> proptest::test_runner::TestCaseResult {
    let gate = bound_gate()?;
    let record = evaluate_bound_decision(
        &gate,
        OPENED_AT_MS,
        OPENING_SEQ,
        &person("bob")?,
        OperatorTrust::LocalSocketClaim,
        &input(GateDecision::Approve)?,
    )?;
    proptest::prop_assert!(record.is_structurally_valid());
    proptest::prop_assert!(record.matches_bound_gate(&gate));
    proptest::prop_assert_eq!(record.binding, gate.binding);
    proptest::prop_assert_eq!(record.operator_trust, Some(OperatorTrust::LocalSocketClaim));
    let receipt = record
        .bound_receipt
        .as_ref()
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("approval receipt missing"))?;
    proptest::prop_assert_eq!(receipt.binding, gate.binding);
    proptest::prop_assert_eq!(&receipt.requester, &person("bob")?);
    proptest::prop_assert_eq!(receipt.risk, gate.gate.risk);
    proptest::prop_assert_eq!(receipt.separation, gate.gate.separation_of_duties);
    proptest::prop_assert_eq!(receipt.action, gate.gate.action);
    proptest::prop_assert_ne!(receipt.digest, GateDigest::ZERO);
    proptest::prop_assert!(verify_bound_receipt(receipt, &gate)?);
    proptest::prop_assert!(verify_receipt(&receipt.receipt, &gate.gate)?);
    Ok(())
}

#[test]
fn bound_break_glass_records_claimed_role_outside_required_role()
-> proptest::test_runner::TestCaseResult {
    let gate = bound_gate()?;
    let mut break_glass = input(GateDecision::BreakGlass)?;
    break_glass.approver_role = ApproverRole::new(String::from("viewer"))
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("viewer role invalid"))?;
    break_glass.break_glass_justification = Some(String::from("prod is down"));
    break_glass.evidence_shown = true;
    let record = evaluate_bound_decision(
        &gate,
        OPENED_AT_MS,
        OPENING_SEQ,
        &person("bob")?,
        OperatorTrust::InProcessCaller,
        &break_glass,
    )?;
    proptest::prop_assert_eq!(record.record.outcome, GateOutcome::BreakGlassApproved);
    let receipt = record
        .bound_receipt
        .as_ref()
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("break-glass receipt missing"))?;
    proptest::prop_assert_eq!(receipt.approver_role.name(), "viewer");
    proptest::prop_assert!(verify_bound_receipt(receipt, &gate)?);
    Ok(())
}

#[test]
fn bound_receipt_digest_is_deterministic_and_field_sensitive()
-> proptest::test_runner::TestCaseResult {
    let gate = bound_gate()?;
    let record = evaluate_bound_decision(
        &gate,
        OPENED_AT_MS,
        OPENING_SEQ,
        &person("bob")?,
        OperatorTrust::InProcessCaller,
        &input(GateDecision::Approve)?,
    )?;
    let base = record
        .bound_receipt
        .as_ref()
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("approval receipt missing"))?;
    let base_digest = compute_bound_receipt_digest(base)?;
    proptest::prop_assert_eq!(
        base_digest,
        compute_bound_receipt_digest(base)?,
        "same receipt must hash identically"
    );
    let mut changed = Vec::new();
    let mut variant = base.clone();
    variant.binding.artifact_digest = digest(90);
    changed.push(variant);
    let mut variant = base.clone();
    variant.binding.policy_digest = digest(91);
    changed.push(variant);
    let mut variant = base.clone();
    variant.binding.input_digest = digest(92);
    changed.push(variant);
    let mut variant = base.clone();
    variant.binding.attempt = 2;
    changed.push(variant);
    let mut variant = base.clone();
    variant.requester = person("carol")?;
    changed.push(variant);
    let mut variant = base.clone();
    variant.approver_role = ApproverRole::new(String::from("viewer"))
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("viewer role invalid"))?;
    changed.push(variant);
    let mut variant = base.clone();
    variant.risk = RiskClass::Low;
    changed.push(variant);
    let mut variant = base.clone();
    variant.separation = SeparationOfDuties::Disabled;
    changed.push(variant);
    let mut variant = base.clone();
    variant.operator_trust = OperatorTrust::LocalSocketClaim;
    changed.push(variant);
    let mut variant = base.clone();
    variant.action = ActionId::new(10);
    changed.push(variant);
    let mut variant = base.clone();
    variant.receipt.gate = GateId::new(8);
    changed.push(variant);
    let mut variant = base.clone();
    variant.receipt.run = RunId::new(4);
    changed.push(variant);
    let mut variant = base.clone();
    variant.receipt.decision = GateDecision::Deny;
    changed.push(variant);
    let mut variant = base.clone();
    variant.receipt.approver = person("carol")?;
    changed.push(variant);
    let mut variant = base.clone();
    variant.receipt.evidence_bundle_digest = digest(93);
    changed.push(variant);
    let mut variant = base.clone();
    variant.receipt.prompt_digest = digest(94);
    changed.push(variant);
    let mut variant = base.clone();
    variant.opening_seq = vb_core::manual_gate::OpeningSeq::new(2);
    changed.push(variant);
    let mut variant = base.clone();
    variant.receipt.decided_at_ms = 501;
    changed.push(variant);
    for variant in changed {
        let changed_digest = compute_bound_receipt_digest(&variant)?;
        proptest::prop_assert_ne!(base_digest, changed_digest);
        proptest::prop_assert!(!verify_bound_receipt(&variant, &gate)?);
    }
    let mut tampered = base.clone();
    tampered.digest = digest(99);
    proptest::prop_assert!(!verify_bound_receipt(&tampered, &gate)?);
    Ok(())
}

#[test]
fn bound_receipt_rejects_wrong_role_even_with_recomputed_digest()
-> proptest::test_runner::TestCaseResult {
    let gate = bound_gate()?;
    let record = evaluate_bound_decision(
        &gate,
        OPENED_AT_MS,
        OPENING_SEQ,
        &person("bob")?,
        OperatorTrust::InProcessCaller,
        &input(GateDecision::Approve)?,
    )?;
    let mut forged = record
        .bound_receipt
        .clone()
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("approval receipt missing"))?;
    forged.approver_role = ApproverRole::new(String::from("viewer"))
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("viewer role invalid"))?;
    forged.digest = compute_bound_receipt_digest(&forged)?;
    proptest::prop_assert!(!verify_bound_receipt(&forged, &gate)?);
    Ok(())
}

#[test]
fn bound_replay_rejects_corrupted_receipt_digest() -> proptest::test_runner::TestCaseResult {
    let gate = bound_gate()?;
    let mut record = evaluate_bound_decision(
        &gate,
        OPENED_AT_MS,
        OPENING_SEQ,
        &person("bob")?,
        OperatorTrust::InProcessCaller,
        &input(GateDecision::Approve)?,
    )?;
    record
        .bound_receipt
        .as_mut()
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("approval receipt missing"))?
        .digest = digest(99);
    let events = vec![
        bound_gate_opened_event(
            gate.clone(),
            0,
            person("bob")?,
            vb_storage::EventSeq::new(1),
        ),
        bound_gate_decision_event(gate.gate.run, vb_storage::EventSeq::new(2), record),
    ];
    proptest::prop_assert_eq!(
        replay_bound_gate_history(&events).err().ok_or_else(|| {
            proptest::test_runner::TestCaseError::fail("corrupt receipt replay accepted")
        })?,
        GateError::BoundReceiptMismatch
    );
    Ok(())
}

#[test]
fn bound_trust_direction_is_structurally_enforced() -> proptest::test_runner::TestCaseResult {
    let gate = bound_gate()?;
    let mut denied = evaluate_bound_decision(
        &gate,
        OPENED_AT_MS,
        OPENING_SEQ,
        &person("bob")?,
        OperatorTrust::InProcessCaller,
        &input(GateDecision::Deny)?,
    )?;
    denied.operator_trust = None;
    proptest::prop_assert!(!denied.is_structurally_valid());

    let mut escalated = evaluate_bound_timeout(&gate, &person("bob")?, 0, 1, 2_000)?;
    escalated.operator_trust = Some(OperatorTrust::InProcessCaller);
    proptest::prop_assert!(!escalated.is_structurally_valid());
    Ok(())
}

#[test]
fn verify_receipt_rejects_non_approval_decision_and_invalid_approver()
-> proptest::test_runner::TestCaseResult {
    let gate = gate()?;
    let record = evaluate_decision(&gate, 0, &person("bob")?, &input(GateDecision::Approve)?)?;
    let base = record
        .receipt
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("approval receipt missing"))?;

    let mut non_approval = base.clone();
    non_approval.decision = GateDecision::Deny;
    non_approval.digest = compute_receipt_digest(
        gate.id.get(),
        gate.run,
        non_approval.decision,
        &non_approval.approver,
        gate.evidence_bundle_digest,
        gate.prompt_digest,
        non_approval.decided_at_ms,
    )?;
    proptest::prop_assert!(!verify_receipt(&non_approval, &gate)?);

    let mut empty_approver = base;
    empty_approver.approver = ApproverId {
        value: String::new(),
    };
    empty_approver.digest = compute_receipt_digest(
        gate.id.get(),
        gate.run,
        empty_approver.decision,
        &empty_approver.approver,
        gate.evidence_bundle_digest,
        gate.prompt_digest,
        empty_approver.decided_at_ms,
    )?;
    proptest::prop_assert!(!verify_receipt(&empty_approver, &gate)?);
    Ok(())
}

#[test]
fn verify_bound_receipt_rejects_disallowed_break_glass_and_self_approval()
-> proptest::test_runner::TestCaseResult {
    let gate = bound_gate()?;
    let mut break_glass = input(GateDecision::BreakGlass)?;
    break_glass.break_glass_justification = Some(String::from("prod is down"));
    break_glass.evidence_shown = true;
    let bg_record = evaluate_bound_decision(
        &gate,
        OPENED_AT_MS,
        OPENING_SEQ,
        &person("bob")?,
        OperatorTrust::InProcessCaller,
        &break_glass,
    )?;
    let bg_receipt = bg_record
        .bound_receipt
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("break-glass receipt missing"))?;

    let mut disallowed_gate = gate.clone();
    disallowed_gate.gate.break_glass_allowed = false;
    proptest::prop_assert!(!verify_bound_receipt(&bg_receipt, &disallowed_gate)?);

    let mut self_bg = bg_receipt;
    self_bg.receipt.approver = person("bob")?;
    self_bg.receipt.digest = compute_receipt_digest(
        gate.gate.id.get(),
        gate.gate.run,
        self_bg.receipt.decision,
        &self_bg.receipt.approver,
        gate.gate.evidence_bundle_digest,
        gate.gate.prompt_digest,
        self_bg.receipt.decided_at_ms,
    )?;
    self_bg.digest = compute_bound_receipt_digest(&self_bg)?;
    proptest::prop_assert!(!verify_bound_receipt(&self_bg, &gate)?);

    let approved = evaluate_bound_decision(
        &gate,
        OPENED_AT_MS,
        OPENING_SEQ,
        &person("bob")?,
        OperatorTrust::InProcessCaller,
        &input(GateDecision::Approve)?,
    )?;
    let mut self_approved = approved
        .bound_receipt
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("approval receipt missing"))?;
    self_approved.receipt.approver = person("bob")?;
    self_approved.receipt.digest = compute_receipt_digest(
        gate.gate.id.get(),
        gate.gate.run,
        self_approved.receipt.decision,
        &self_approved.receipt.approver,
        gate.gate.evidence_bundle_digest,
        gate.gate.prompt_digest,
        self_approved.receipt.decided_at_ms,
    )?;
    self_approved.digest = compute_bound_receipt_digest(&self_approved)?;
    proptest::prop_assert!(!verify_bound_receipt(&self_approved, &gate)?);
    Ok(())
}

#[test]
fn low_risk_self_break_glass_is_refused_and_forged_receipt_does_not_verify()
-> proptest::test_runner::TestCaseResult {
    let mut gate = bound_gate()?;
    gate.gate.risk = RiskClass::Low;
    let mut own = input(GateDecision::BreakGlass)?;
    own.break_glass_justification = Some(String::from("prod is down"));
    own.evidence_shown = true;
    let mut self_own = own.clone();
    self_own.requester = person("alice")?;
    let refused = evaluate_bound_decision(
        &gate,
        OPENED_AT_MS,
        OPENING_SEQ,
        &person("alice")?,
        OperatorTrust::InProcessCaller,
        &self_own,
    );
    proptest::prop_assert_eq!(
        refused.err(),
        Some(GateError::SeparationOfDutiesViolation)
    );

    let record = evaluate_bound_decision(
        &gate,
        OPENED_AT_MS,
        OPENING_SEQ,
        &person("bob")?,
        OperatorTrust::InProcessCaller,
        &own,
    )?;
    let mut forged = record
        .bound_receipt
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("break-glass receipt missing"))?;
    proptest::prop_assert!(verify_bound_receipt(&forged, &gate)?);
    forged.requester = person("alice")?;
    forged.digest = compute_bound_receipt_digest(&forged)?;
    proptest::prop_assert!(!verify_bound_receipt(&forged, &gate)?);
    Ok(())
}

#[test]
fn recovery_refuses_journaled_self_break_glass_on_low_risk_gate()
-> proptest::test_runner::TestCaseResult {
    let mut strict = bound_gate()?;
    strict.gate.risk = RiskClass::Low;
    let mut lax = strict.clone();
    lax.gate.separation_of_duties = SeparationOfDuties::Disabled;
    let mut own = input(GateDecision::BreakGlass)?;
    own.break_glass_justification = Some(String::from("prod is down"));
    let mut record = evaluate_bound_decision(
        &lax,
        OPENED_AT_MS,
        OPENING_SEQ,
        &person("bob")?,
        OperatorTrust::InProcessCaller,
        &own,
    )?;
    // Older code let the requester break glass their own gate: rewrite the
    // durable decision to the self-approval it would have recorded under the
    // strict gate.
    record.record.requester = person("alice")?;
    let mut own_bound = record
        .bound_receipt
        .take()
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("break-glass receipt missing"))?;
    own_bound.requester = person("alice")?;
    own_bound.separation = SeparationOfDuties::DistinctFromRequester;
    own_bound.digest = compute_bound_receipt_digest(&own_bound)?;
    record.bound_receipt = Some(own_bound);
    let journal = vec![
        bound_gate_opened_event(
            strict.clone(),
            OPENED_AT_MS,
            person("alice")?,
            vb_storage::EventSeq::new(1),
        ),
        bound_gate_decision_event(strict.gate.run, vb_storage::EventSeq::new(2), record),
    ];
    proptest::prop_assert_eq!(
        reconstruct_bound_open_gates(&journal).err(),
        Some(GateError::ReplaySeparationViolation { gate: 7 })
    );
    Ok(())
}

// The oracle assembles one byte string, rather than replaying the streaming hasher.
fn framed(text: &str) -> Result<Vec<u8>, std::num::TryFromIntError> {
    Ok([u64::try_from(text.len())?.to_le_bytes().as_slice(), text.as_bytes()].concat())
}

proptest::proptest! {
    #[test]
    fn slice_d_receipt_v1(name in "[a-zé界]{1,30}", time: u64, gate: u64, run: u64, emergency: bool, evidence: [u8; 32]) {
        let decision = if emergency { GateDecision::BreakGlass } else { GateDecision::Approve };
        let actual = compute_receipt_digest(gate, RunId::new(run), decision, &person(&name)?,
            GateDigest::from_bytes(evidence), digest(9), time)?;
        let wire = [b"vb-gate-receipt-v1".as_slice(), &gate.to_le_bytes(), &run.to_le_bytes(),
            &[if emergency {4} else {0}], &framed(&name)?, &evidence, &[9;32], &time.to_le_bytes()].concat();
        proptest::prop_assert_eq!(actual.as_bytes(), *blake3::hash(&wire).as_bytes());
    }

    #[test]
    fn slice_d_receipt_v2(name in "[a-zé界]{1,30}", sequence in 1..=u64::MAX, attempt in 1..=u16::MAX,
        time in 0..1000u64, local: bool, policy: [u8;32]) {
        let mut gate = bound_gate()?;
        gate.binding.attempt = attempt;
        gate.binding.policy_digest = GateDigest::from_bytes(policy);
        proptest::prop_assume!(policy != [0;32]);
        let mut request = input(GateDecision::Approve)?;
        request.approver = person(&name)?;
        request.decided_at_ms = time;
        let trust = if local {OperatorTrust::LocalSocketClaim} else {OperatorTrust::InProcessCaller};
        let outcome = evaluate_bound_decision(&gate, 0, sequence, &person("bob")?, trust, &request)?;
        let receipt = outcome.bound_receipt.ok_or_else(|| proptest::test_runner::TestCaseError::fail("no receipt"))?;
        let wire = [b"vb-gate-receipt-v2".as_slice(), &7u64.to_le_bytes(), &3u64.to_le_bytes(),
            &9u16.to_le_bytes(), &[0,2,1], &framed(&name)?, &framed("deploy-approver")?, &framed("bob")?,
            &[1;32], &[2;32], &[4;32], &policy, &[6;32], &attempt.to_le_bytes(), &sequence.to_le_bytes(),
            &[u8::from(!local)], &time.to_le_bytes()].concat();
        proptest::prop_assert_eq!(compute_bound_receipt_digest(&receipt)?.as_bytes(), *blake3::hash(&wire).as_bytes());
    }
}
