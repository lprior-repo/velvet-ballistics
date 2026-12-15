#[test]
fn replay_reconstructs_history_without_effects() -> proptest::test_runner::TestCaseResult {
    let gate = gate()?;
    let approved = evaluate_decision(&gate, 0, &person("bob")?, &input(GateDecision::Approve)?)?;
    let denied = evaluate_decision(&gate, 0, &person("bob")?, &input(GateDecision::Deny)?)?;
    let escalated = evaluate_timeout(&gate, &person("bob")?, 0, 2_000)?;

    let replay = replay_gate_outcome(&approved, &gate)?;
    proptest::prop_assert_eq!(replay.outcome, GateOutcome::Approved);
    proptest::prop_assert_eq!(
        replay.receipt_digest,
        approved.receipt.as_ref().map(|r| r.digest)
    );
    proptest::prop_assert!(!replay.escalated);

    let denied_replay = replay_gate_outcome(&denied, &gate)?;
    proptest::prop_assert_eq!(denied_replay.receipt_digest, None);

    let escalated_replay = replay_gate_outcome(&escalated, &gate)?;
    proptest::prop_assert!(escalated_replay.escalated);
    proptest::prop_assert_eq!(escalated_replay.decision, None);

    let mut tampered = approved.clone();
    tampered.evidence_bundle_digest = digest(99);
    let err = replay_gate_outcome(&tampered, &gate)
        .err()
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("expected error"))?;
    proptest::prop_assert_eq!(err, GateError::RecordGateMismatch);

    let events = vec![
        gate_decision_event(gate.run, vb_storage::EventSeq::new(1), approved),
        gate_decision_event(gate.run, vb_storage::EventSeq::new(2), denied),
        gate_decision_event(gate.run, vb_storage::EventSeq::new(3), escalated),
    ];
    let history = replay_gate_history(&events)?;
    proptest::prop_assert_eq!(history.len(), 3);
    proptest::prop_assert_eq!(history[0].outcome, GateOutcome::Approved);
    proptest::prop_assert_eq!(history[1].outcome, GateOutcome::Denied);
    proptest::prop_assert_eq!(history[2].outcome, GateOutcome::Escalated);
    Ok(())
}

#[test]
fn journal_event_round_trips_through_postcard() -> proptest::test_runner::TestCaseResult {
    let gate = gate()?;
    let record = evaluate_decision(&gate, 0, &person("bob")?, &input(GateDecision::Approve)?)?;
    let event = gate_decision_event(gate.run, vb_storage::EventSeq::new(1), record.clone());
    proptest::prop_assert_eq!(event.run_id(), gate.run);
    proptest::prop_assert_eq!(event.seq(), vb_storage::EventSeq::new(1));
    proptest::prop_assert_eq!(event.record_kind(), vb_storage::RecordKind::GateDecision);
    let bytes = postcard::to_allocvec(&event)?;
    let decoded: vb_storage::JournalEvent = postcard::from_bytes(&bytes)?;
    proptest::prop_assert_eq!(&decoded, &event);
    let history = replay_gate_history(std::slice::from_ref(&decoded))?;
    proptest::prop_assert_eq!(history.len(), 1);
    proptest::prop_assert_eq!(history[0].outcome, GateOutcome::Approved);
    proptest::prop_assert_eq!(history[0].receipt_digest, record.receipt.map(|r| r.digest));
    Ok(())
}

#[test]
fn gate_opened_event_round_trips_through_postcard() -> proptest::test_runner::TestCaseResult {
    let gate = gate()?;
    let event = gate_opened_event(
        gate.clone(),
        100,
        person("bob")?,
        vb_storage::EventSeq::new(1),
    );
    proptest::prop_assert_eq!(event.run_id(), gate.run);
    proptest::prop_assert_eq!(event.seq(), vb_storage::EventSeq::new(1));
    proptest::prop_assert_eq!(event.record_kind(), vb_storage::RecordKind::GateOpened);
    let bytes = postcard::to_allocvec(&event)?;
    let decoded: vb_storage::JournalEvent = postcard::from_bytes(&bytes)?;
    proptest::prop_assert_eq!(&decoded, &event);
    let open = reconstruct_open_gates(std::slice::from_ref(&decoded))?;
    proptest::prop_assert_eq!(open.len(), 1);
    proptest::prop_assert_eq!(&open[0].gate, &gate);
    proptest::prop_assert_eq!(open[0].opened_at_ms, 100);
    proptest::prop_assert_eq!(&open[0].requester, &person("bob")?);
    proptest::prop_assert_eq!(&open[0].delegated_to, &None);
    Ok(())
}

#[test]
fn reconstruct_open_gates_folds_open_and_close_in_order() -> proptest::test_runner::TestCaseResult {
    let gate = gate()?;
    let mut other = gate.clone();
    other.id = GateId::new(8);
    let opened = gate_opened_event(
        gate.clone(),
        0,
        person("bob")?,
        vb_storage::EventSeq::new(1),
    );
    let other_opened = gate_opened_event(
        other.clone(),
        10,
        person("bob")?,
        vb_storage::EventSeq::new(2),
    );
    let denied = gate_decision_event(
        gate.run,
        vb_storage::EventSeq::new(3),
        evaluate_decision(&gate, 0, &person("bob")?, &input(GateDecision::Deny)?)?,
    );

    let open = reconstruct_open_gates(&[opened.clone(), other_opened.clone()])?;
    proptest::prop_assert_eq!(open.len(), 2);
    proptest::prop_assert_eq!(&open[0].gate, &gate);
    proptest::prop_assert_eq!(&open[1].gate, &other);

    let open = reconstruct_open_gates(&[opened, other_opened, denied])?;
    proptest::prop_assert_eq!(open.len(), 1);
    proptest::prop_assert_eq!(&open[0].gate, &other);

    for decision in [
        GateDecision::Approve,
        GateDecision::BreakGlass,
        GateDecision::Deny,
    ] {
        let mut decision_input = input(decision)?;
        if decision == GateDecision::BreakGlass {
            decision_input.break_glass_justification = Some("prod is down".to_string());
        }
        let opened = gate_opened_event(
            gate.clone(),
            0,
            person("bob")?,
            vb_storage::EventSeq::new(1),
        );
        let decided = gate_decision_event(
            gate.run,
            vb_storage::EventSeq::new(2),
            evaluate_decision(&gate, 0, &person("bob")?, &decision_input)?,
        );
        proptest::prop_assert!(
            reconstruct_open_gates(&[opened, decided])?.is_empty(),
            "{decision:?} must close the gate"
        );
    }
    let opened = gate_opened_event(
        gate.clone(),
        0,
        person("bob")?,
        vb_storage::EventSeq::new(1),
    );
    let escalated = gate_decision_event(
        gate.run,
        vb_storage::EventSeq::new(2),
        evaluate_timeout(&gate, &person("bob")?, 0, 2_000)?,
    );
    proptest::prop_assert!(
        reconstruct_open_gates(&[opened, escalated])?.is_empty(),
        "escalation must close the gate"
    );
    Ok(())
}

#[test]
fn reconstruct_open_gates_keeps_gate_on_more_evidence_and_delegation()
-> proptest::test_runner::TestCaseResult {
    let gate = gate()?;
    let opened = gate_opened_event(
        gate.clone(),
        0,
        person("bob")?,
        vb_storage::EventSeq::new(1),
    );
    let more = gate_decision_event(
        gate.run,
        vb_storage::EventSeq::new(2),
        evaluate_decision(
            &gate,
            0,
            &person("bob")?,
            &input(GateDecision::RequestMoreEvidence)?,
        )?,
    );
    let open = reconstruct_open_gates(&[opened.clone(), more])?;
    proptest::prop_assert_eq!(open.len(), 1);
    proptest::prop_assert_eq!(&open[0].delegated_to, &None);

    let mut delegate_input = input(GateDecision::Delegate)?;
    delegate_input.delegated_to = Some(person("carol")?);
    let delegated = gate_decision_event(
        gate.run,
        vb_storage::EventSeq::new(3),
        evaluate_decision(&gate, 0, &person("bob")?, &delegate_input)?,
    );
    let open = reconstruct_open_gates(&[opened, delegated])?;
    proptest::prop_assert_eq!(open.len(), 1);
    proptest::prop_assert_eq!(&open[0].delegated_to, &Some(person("carol")?));
    Ok(())
}
