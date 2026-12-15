fn recover_from_durable_bytes(
    gate: &BoundManualGate,
    decided: vb_core::manual_gate::BoundGateOutcomeRecord,
) -> Result<Vec<vb_storage::JournalEvent>, proptest::test_runner::TestCaseError> {
    let live_journal = vec![
        bound_gate_opened_event(
            gate.clone(),
            0,
            person("bob")?,
            vb_storage::EventSeq::new(1),
        ),
        bound_gate_decision_event(gate.gate.run, vb_storage::EventSeq::new(2), decided),
    ];
    let durable = live_journal
        .iter()
        .map(postcard::to_allocvec)
        .collect::<Result<Vec<Vec<u8>>, _>>()?;
    drop(live_journal);
    Ok(durable
        .iter()
        .map(|bytes| postcard::from_bytes::<vb_storage::JournalEvent>(bytes))
        .collect::<Result<Vec<_>, _>>()?)
}

fn assert_closed_after_replay(
    recovered: &[vb_storage::JournalEvent],
    expected_outcome: GateOutcome,
    expected_decision: GateDecision,
    expected_digest: GateDigest,
) -> proptest::test_runner::TestCaseResult {
    proptest::prop_assert!(
        reconstruct_bound_open_gates(recovered)?.is_empty(),
        "decided gate must be closed after cold recovery"
    );
    let replay = replay_bound_gate_history(recovered)?;
    proptest::prop_assert_eq!(replay.len(), 1);
    let outcome = replay
        .first()
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("decision replay missing"))?;
    proptest::prop_assert_eq!(outcome.outcome, expected_outcome);
    proptest::prop_assert_eq!(outcome.decision, Some(expected_decision));
    proptest::prop_assert_eq!(outcome.bound_receipt_digest, Some(expected_digest));

    proptest::prop_assert_eq!(reconstruct_bound_open_gates(recovered)?.len(), 0);
    proptest::prop_assert_eq!(replay_bound_gate_history(recovered)?, replay);
    Ok(())
}

fn assert_recovers_closed(
    gate: &BoundManualGate,
    decided: vb_core::manual_gate::BoundGateOutcomeRecord,
    expected_outcome: GateOutcome,
    expected_decision: GateDecision,
) -> proptest::test_runner::TestCaseResult {
    let expected_digest = decided
        .bound_receipt
        .as_ref()
        .map(|receipt| receipt.digest)
        .ok_or("decision receipt missing")
        .map_err(proptest::test_runner::TestCaseError::fail)?;
    let recovered = recover_from_durable_bytes(gate, decided)?;
    assert_closed_after_replay(
        &recovered,
        expected_outcome,
        expected_decision,
        expected_digest,
    )
}

#[test]
fn bound_approval_recovers_closed_from_durable_bytes_alone() -> proptest::test_runner::TestCaseResult
{
    let gate = bound_gate()?;
    let approved = evaluate_bound_decision(
        &gate,
        OPENED_AT_MS,
        OPENING_SEQ,
        &person("bob")?,
        OperatorTrust::LocalSocketClaim,
        &input(GateDecision::Approve)?,
    )?;
    assert_recovers_closed(
        &gate,
        approved,
        GateOutcome::Approved,
        GateDecision::Approve,
    )
    .map_err(|error| proptest::test_runner::TestCaseError::fail(error.to_string()))
}

#[test]
fn bound_break_glass_recovers_closed_from_durable_bytes_alone()
-> proptest::test_runner::TestCaseResult {
    let gate = bound_gate()?;
    let mut break_glass = input(GateDecision::BreakGlass)?;
    break_glass.break_glass_justification = Some(String::from("prod is down"));
    break_glass.evidence_shown = true;
    let broken = evaluate_bound_decision(
        &gate,
        OPENED_AT_MS,
        OPENING_SEQ,
        &person("bob")?,
        OperatorTrust::LocalSocketClaim,
        &break_glass,
    )?;
    assert_recovers_closed(
        &gate,
        broken,
        GateOutcome::BreakGlassApproved,
        GateDecision::BreakGlass,
    )
    .map_err(|error| proptest::test_runner::TestCaseError::fail(error.to_string()))
}
