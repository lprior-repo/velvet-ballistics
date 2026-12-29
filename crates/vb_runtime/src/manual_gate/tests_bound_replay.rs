#[test]
fn bound_replay_rejects_decision_without_opening() -> proptest::test_runner::TestCaseResult {
    let gate = bound_gate()?;
    let record = evaluate_bound_decision(
        &gate,
        0,
        1,
        &person("bob")?,
        OperatorTrust::InProcessCaller,
        &input(GateDecision::Approve)?,
    )?;
    let decision = bound_gate_decision_event(gate.gate.run, vb_storage::EventSeq::new(1), record);
    proptest::prop_assert_eq!(
        replay_bound_gate_history(&[decision]),
        Err(GateError::ReplayDecisionWithoutOpenGate { gate: 7 })
    );
    Ok(())
}

#[test]
fn bound_path_rejects_zero_binding_and_legacy_path_stays_legacy()
-> proptest::test_runner::TestCaseResult {
    let mut invalid = bound_gate()?;
    invalid.binding.attempt = 0;
    let err = evaluate_bound_decision(
        &invalid,
        0,
        1,
        &person("bob")?,
        OperatorTrust::InProcessCaller,
        &input(GateDecision::Approve)?,
    )
    .err()
    .ok_or_else(|| proptest::test_runner::TestCaseError::fail("zero attempt was accepted"))?;
    proptest::prop_assert_eq!(err, GateError::InvalidGate);

    let legacy = evaluate_decision(
        &invalid.gate,
        0,
        &person("bob")?,
        &input(GateDecision::Approve)?,
    );
    proptest::prop_assert_eq!(legacy?.outcome, GateOutcome::Approved);
    Ok(())
}

#[test]
fn bound_replay_allows_gate_id_reuse_after_closure() -> proptest::test_runner::TestCaseResult {
    let gate = bound_gate()?;
    let first = evaluate_bound_decision(
        &gate,
        0,
        1,
        &person("bob")?,
        OperatorTrust::InProcessCaller,
        &input(GateDecision::Approve)?,
    )?;
    let mut second_input = input(GateDecision::Approve)?;
    second_input.decided_at_ms = 800;
    let second = evaluate_bound_decision(
        &gate,
        700,
        3,
        &person("bob")?,
        OperatorTrust::InProcessCaller,
        &second_input,
    )?;
    let events = vec![
        bound_gate_opened_event(
            gate.clone(),
            0,
            person("bob")?,
            vb_storage::EventSeq::new(1),
        ),
        bound_gate_decision_event(gate.gate.run, vb_storage::EventSeq::new(2), first),
        bound_gate_opened_event(
            gate.clone(),
            700,
            person("bob")?,
            vb_storage::EventSeq::new(3),
        ),
        bound_gate_decision_event(gate.gate.run, vb_storage::EventSeq::new(4), second),
    ];
    let replay = replay_bound_gate_history(&events)?;
    proptest::prop_assert_eq!(replay.len(), 2);
    proptest::prop_assert_eq!(
        replay
            .first()
            .ok_or_else(|| proptest::test_runner::TestCaseError::fail("first replay missing"))?
            .outcome,
        GateOutcome::Approved
    );
    proptest::prop_assert_eq!(
        replay
            .get(1)
            .ok_or_else(|| proptest::test_runner::TestCaseError::fail("second replay missing"))?
            .outcome,
        GateOutcome::Approved
    );
    Ok(())
}

#[test]
fn stale_decision_cannot_close_same_timestamp_reopened_gate()
-> proptest::test_runner::TestCaseResult {
    let gate = bound_gate()?;
    let mut deny = input(GateDecision::Deny)?;
    deny.decided_at_ms = 500;
    let stale = evaluate_bound_decision(
        &gate,
        0,
        10,
        &person("bob")?,
        OperatorTrust::InProcessCaller,
        &deny,
    )?;
    let events = vec![
        bound_gate_opened_event(
            gate.clone(),
            0,
            person("bob")?,
            vb_storage::EventSeq::new(10),
        ),
        bound_gate_decision_event(gate.gate.run, vb_storage::EventSeq::new(11), stale.clone()),
        bound_gate_opened_event(
            gate.clone(),
            0,
            person("bob")?,
            vb_storage::EventSeq::new(12),
        ),
        bound_gate_decision_event(gate.gate.run, vb_storage::EventSeq::new(13), stale),
    ];
    proptest::prop_assert_eq!(
        replay_bound_gate_history(&events),
        Err(GateError::ReplayBoundGateMismatch { gate: 7 })
    );
    proptest::prop_assert_eq!(
        crate::manual_gate::reconstruct_bound_open_gates(&events),
        Err(GateError::ReplayBoundGateMismatch { gate: 7 })
    );
    Ok(())
}

#[test]
fn legacy_approval_cannot_close_a_bound_gate_during_recovery()
-> proptest::test_runner::TestCaseResult {
    let bound = bound_gate()?;
    let legacy = evaluate_decision(
        &bound.gate,
        0,
        &person("bob")?,
        &input(GateDecision::Approve)?,
    )?;
    let events = vec![
        bound_gate_opened_event(
            bound.clone(),
            0,
            person("bob")?,
            vb_storage::EventSeq::new(1),
        ),
        gate_decision_event(bound.gate.run, vb_storage::EventSeq::new(2), legacy),
    ];
    proptest::prop_assert_eq!(replay_bound_gate_history(&events)?.len(), 0);
    let restored = crate::manual_gate::reconstruct_bound_open_gates(&events)?;
    proptest::prop_assert_eq!(restored.len(), 1);
    let open = restored.first().ok_or_else(|| {
        proptest::test_runner::TestCaseError::fail("recovered bound gate missing")
    })?;
    proptest::prop_assert_eq!(&open.gate, &bound);
    proptest::prop_assert_eq!(open.opening_seq, 1);
    Ok(())
}

#[test]
fn bound_replay_rejects_decision_that_does_not_match_opening()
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
    let mut changed = gate.clone();
    changed.binding.input_digest = digest(99);
    let events = vec![
        bound_gate_opened_event(changed, 0, person("bob")?, vb_storage::EventSeq::new(1)),
        bound_gate_decision_event(gate.gate.run, vb_storage::EventSeq::new(2), record.clone()),
    ];
    let err = replay_bound_gate_history(&events).err().ok_or_else(|| {
        proptest::test_runner::TestCaseError::fail("mismatched opening was accepted")
    })?;
    proptest::prop_assert_eq!(err, GateError::ReplayBoundGateMismatch { gate: 7 });
    let requester_changed = vec![
        bound_gate_opened_event(
            gate.clone(),
            0,
            person("carol")?,
            vb_storage::EventSeq::new(1),
        ),
        bound_gate_decision_event(gate.gate.run, vb_storage::EventSeq::new(2), record),
    ];
    let err = replay_bound_gate_history(&requester_changed)
        .err()
        .ok_or_else(|| {
            proptest::test_runner::TestCaseError::fail("mismatched requester was accepted")
        })?;
    proptest::prop_assert_eq!(err, GateError::ReplayBoundGateMismatch { gate: 7 });
    Ok(())
}

#[test]
fn bound_receipt_rejects_stale_binding_and_duplicate_replay()
-> proptest::test_runner::TestCaseResult {
    let gate = bound_gate()?;
    let record = evaluate_bound_decision(
        &gate,
        OPENED_AT_MS,
        1,
        &person("bob")?,
        OperatorTrust::InProcessCaller,
        &input(GateDecision::Approve)?,
    )?;
    let mut stale = gate.clone();
    stale.binding.input_digest = digest(99);
    proptest::prop_assert!(!verify_bound_receipt(
        record
            .bound_receipt
            .as_ref()
            .ok_or_else(|| proptest::test_runner::TestCaseError::fail(
                "approval receipt missing"
            ))?,
        &stale
    )?);

    let events = vec![
        bound_gate_opened_event(
            gate.clone(),
            0,
            person("bob")?,
            vb_storage::EventSeq::new(1),
        ),
        bound_gate_decision_event(gate.gate.run, vb_storage::EventSeq::new(2), record.clone()),
        bound_gate_decision_event(gate.gate.run, vb_storage::EventSeq::new(3), record),
    ];
    let err = replay_bound_gate_history(&events).err().ok_or_else(|| {
        proptest::test_runner::TestCaseError::fail("duplicate receipt replay was accepted")
    })?;
    proptest::prop_assert_eq!(err, GateError::ReplayDecisionAfterClose { gate: 7 });
    proptest::prop_assert!(
        matches!(
            crate::manual_gate::reconstruct_bound_open_gates(&events),
            Err(GateError::ReplayDecisionAfterClose { gate: 7 })
        ),
        "assertion failed: {}",
        stringify!(matches!(
            crate::manual_gate::reconstruct_bound_open_gates(&events),
            Err(GateError::ReplayDecisionAfterClose { gate: 7 })
        ))
    );
    Ok(())
}

#[test]
fn bound_events_round_trip_and_legacy_replay_ignores_them() -> proptest::test_runner::TestCaseResult
{
    let gate = bound_gate()?;
    let record = evaluate_bound_decision(
        &gate,
        OPENED_AT_MS,
        OPENING_SEQ,
        &person("bob")?,
        OperatorTrust::InProcessCaller,
        &input(GateDecision::Approve)?,
    )?;
    let opened = bound_gate_opened_event(
        gate.clone(),
        0,
        person("bob")?,
        vb_storage::EventSeq::new(1),
    );
    let decision =
        bound_gate_decision_event(gate.gate.run, vb_storage::EventSeq::new(2), record.clone());
    for event in [&opened, &decision] {
        let bytes = postcard::to_allocvec(event)?;
        let decoded: vb_storage::JournalEvent = postcard::from_bytes(&bytes)?;
        proptest::prop_assert_eq!(&decoded, event);
    }
    proptest::prop_assert_eq!(
        replay_gate_history(&[opened.clone(), decision.clone()])?.len(),
        0
    );
    let bound = replay_bound_gate_history(&[opened, decision])?;
    proptest::prop_assert_eq!(bound.len(), 1);
    let replay = bound
        .first()
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("bound replay missing"))?;
    proptest::prop_assert_eq!(replay.outcome, GateOutcome::Approved);
    proptest::prop_assert_eq!(
        replay.bound_receipt_digest,
        record.bound_receipt.as_ref().map(|r| r.digest)
    );
    Ok(())
}

#[test]
fn bound_break_glass_still_requires_evidence_display() -> proptest::test_runner::TestCaseResult {
    let gate = bound_gate()?;
    let mut break_glass = input(GateDecision::BreakGlass)?;
    break_glass.break_glass_justification = Some("prod is down".to_string());
    break_glass.evidence_shown = false;
    let err = evaluate_bound_decision(
        &gate,
        OPENED_AT_MS,
        OPENING_SEQ,
        &person("bob")?,
        OperatorTrust::InProcessCaller,
        &break_glass,
    )
    .err()
    .ok_or_else(|| {
        proptest::test_runner::TestCaseError::fail("break-glass without evidence was accepted")
    })?;
    proptest::prop_assert_eq!(err, GateError::EvidenceNotShown);
    Ok(())
}

#[test]
fn bound_recovery_rechecks_high_risk_facts_outside_receipt() -> proptest::test_runner::TestCaseResult
{
    let gate = bound_gate()?;
    let valid = evaluate_bound_decision(
        &gate,
        0,
        1,
        &person("bob")?,
        OperatorTrust::InProcessCaller,
        &input(GateDecision::Approve)?,
    )?;
    let mut hidden = valid.clone();
    hidden.record.evidence_shown = false;
    let mut blank = valid;
    blank.record.reason = Some(" \t".into());
    for (record, error) in [
        (hidden, GateError::EvidenceNotShown),
        (blank, GateError::ReasonRequired),
    ] {
        proptest::prop_assert!(record.is_structurally_valid());
        let mut journal = opened_journal(&gate)?;
        journal.push(bound_gate_decision_event(
            gate.gate.run,
            vb_storage::EventSeq::new(2),
            record,
        ));
        proptest::prop_assert_eq!(reconstruct_bound_open_gates(&journal), Err(error.clone()));
        proptest::prop_assert_eq!(replay_bound_gate_history(&journal), Err(error));
    }
    Ok(())
}

#[test]
fn bound_recovery_rejects_same_person_even_with_fresh_digest()
-> proptest::test_runner::TestCaseResult {
    let mut gate = bound_gate()?;
    gate.gate.separation_of_duties = SeparationOfDuties::Disabled;
    let submitted = input(GateDecision::Approve)?;
    let mut record = evaluate_bound_decision(
        &gate,
        0,
        1,
        &person("bob")?,
        OperatorTrust::InProcessCaller,
        &submitted,
    )?;
    let requester = person("alice ")?;
    record.record.requester = requester.clone();
    let receipt = record
        .bound_receipt
        .as_mut()
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("missing receipt"))?;
    receipt.requester = requester.clone();
    receipt.digest = compute_bound_receipt_digest(receipt)?;
    proptest::prop_assert!(record.is_structurally_valid());
    let events = [
        bound_gate_opened_event(gate.clone(), 0, requester, vb_storage::EventSeq::new(1)),
        bound_gate_decision_event(gate.gate.run, vb_storage::EventSeq::new(2), record),
    ];
    let result = reconstruct_bound_open_gates(&events);
    proptest::prop_assert_eq!(
        result,
        Err(GateError::ReplaySeparationViolation { gate: 7 })
    );
    Ok(())
}
