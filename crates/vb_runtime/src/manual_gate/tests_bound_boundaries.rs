#[test]
fn deny_is_terminal_without_approval_receipt() -> proptest::test_runner::TestCaseResult {
    let gate = bound_gate()?;
    let denied = evaluate_bound_decision(
        &gate,
        OPENED_AT_MS,
        OPENING_SEQ,
        &person("bob")?,
        OperatorTrust::InProcessCaller,
        &input(GateDecision::Deny)?,
    )?;
    proptest::prop_assert_eq!(denied.record.outcome, GateOutcome::Denied);
    proptest::prop_assert_eq!(denied.record.receipt.as_ref(), None);
    proptest::prop_assert_eq!(denied.bound_receipt.as_ref(), None);
    let mut journal = opened_journal(&gate)?;
    journal.push(bound_gate_decision_event(
        gate.gate.run,
        vb_storage::EventSeq::new(2),
        denied,
    ));
    proptest::prop_assert_eq!(reconstruct_bound_open_gates(&journal)?.len(), 0);
    let replay = replay_bound_gate_history(&journal)?;
    proptest::prop_assert_eq!(replay.len(), 1);
    let outcome = replay
        .first()
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("deny replay missing"))?;
    proptest::prop_assert_eq!(outcome.outcome, GateOutcome::Denied);
    proptest::prop_assert_eq!(outcome.bound_receipt_digest, None);
    Ok(())
}

#[test]
fn request_more_evidence_keeps_gate_pending_without_receipt()
-> proptest::test_runner::TestCaseResult {
    let gate = bound_gate()?;
    let more = evaluate_bound_decision(
        &gate,
        OPENED_AT_MS,
        OPENING_SEQ,
        &person("bob")?,
        OperatorTrust::InProcessCaller,
        &input(GateDecision::RequestMoreEvidence)?,
    )?;
    proptest::prop_assert_eq!(more.record.outcome, GateOutcome::MoreEvidenceRequested);
    proptest::prop_assert_eq!(more.record.receipt.as_ref(), None);
    proptest::prop_assert_eq!(more.bound_receipt.as_ref(), None);
    let mut journal = opened_journal(&gate)?;
    journal.push(bound_gate_decision_event(
        gate.gate.run,
        vb_storage::EventSeq::new(2),
        more,
    ));
    assert_opening_still_pending(&journal)?;
    let replay = replay_bound_gate_history(&journal)?;
    proptest::prop_assert_eq!(replay.len(), 1);
    let outcome = replay.first().ok_or_else(|| {
        proptest::test_runner::TestCaseError::fail("more-evidence replay missing")
    })?;
    proptest::prop_assert_eq!(outcome.outcome, GateOutcome::MoreEvidenceRequested);
    proptest::prop_assert_eq!(outcome.bound_receipt_digest, None);
    Ok(())
}

#[test]
fn delegate_records_target_but_leaves_no_approval_receipt() -> proptest::test_runner::TestCaseResult
{
    let gate = bound_gate()?;
    let mut delegation = input(GateDecision::Delegate)?;
    delegation.delegated_to = Some(person("carol")?);
    let delegated = evaluate_bound_decision(
        &gate,
        OPENED_AT_MS,
        OPENING_SEQ,
        &person("bob")?,
        OperatorTrust::InProcessCaller,
        &delegation,
    )?;
    proptest::prop_assert_eq!(delegated.record.outcome, GateOutcome::Delegated);
    proptest::prop_assert_eq!(delegated.record.receipt.as_ref(), None);
    proptest::prop_assert_eq!(delegated.bound_receipt.as_ref(), None);
    let mut journal = opened_journal(&gate)?;
    journal.push(bound_gate_decision_event(
        gate.gate.run,
        vb_storage::EventSeq::new(2),
        delegated,
    ));
    let open = reconstruct_bound_open_gates(&journal)?;
    proptest::prop_assert_eq!(open.len(), 1, "delegation must not close the gate");
    proptest::prop_assert_eq!(
        open.first()
            .and_then(|pending| pending.delegated_to.clone()),
        Some(person("carol")?)
    );
    let replay = replay_bound_gate_history(&journal)?;
    proptest::prop_assert_eq!(replay.len(), 1);
    let outcome = replay
        .first()
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("delegation replay missing"))?;
    proptest::prop_assert_eq!(outcome.outcome, GateOutcome::Delegated);
    proptest::prop_assert_eq!(outcome.bound_receipt_digest, None);
    Ok(())
}

#[test]
fn replay_rejects_approval_by_non_delegate_and_accepts_delegate()
-> proptest::test_runner::TestCaseResult {
    let gate = bound_gate()?;
    let gate_id = gate.gate.id.get();
    let mut delegation = input(GateDecision::Delegate)?;
    delegation.delegated_to = Some(person("carol")?);
    let delegated = evaluate_bound_decision(
        &gate,
        OPENED_AT_MS,
        OPENING_SEQ,
        &person("bob")?,
        OperatorTrust::InProcessCaller,
        &delegation,
    )?;
    let mut outsider = input(GateDecision::Approve)?;
    outsider.approver = person("dave")?;
    let by_outsider = evaluate_bound_decision(
        &gate,
        OPENED_AT_MS,
        OPENING_SEQ,
        &person("bob")?,
        OperatorTrust::InProcessCaller,
        &outsider,
    )?;
    let mut delegate = input(GateDecision::Approve)?;
    delegate.approver = person("carol")?;
    let by_delegate = evaluate_bound_decision(
        &gate,
        OPENED_AT_MS,
        OPENING_SEQ,
        &person("bob")?,
        OperatorTrust::InProcessCaller,
        &delegate,
    )?;

    let mut outsider_journal = opened_journal(&gate)?;
    outsider_journal.push(bound_gate_decision_event(
        gate.gate.run,
        vb_storage::EventSeq::new(2),
        delegated.clone(),
    ));
    outsider_journal.push(bound_gate_decision_event(
        gate.gate.run,
        vb_storage::EventSeq::new(3),
        by_outsider,
    ));
    proptest::prop_assert_eq!(
        replay_bound_gate_history(&outsider_journal).err(),
        Some(GateError::ReplayWrongDelegate { gate: gate_id })
    );

    let mut delegate_journal = opened_journal(&gate)?;
    delegate_journal.push(bound_gate_decision_event(
        gate.gate.run,
        vb_storage::EventSeq::new(2),
        delegated,
    ));
    delegate_journal.push(bound_gate_decision_event(
        gate.gate.run,
        vb_storage::EventSeq::new(3),
        by_delegate,
    ));
    proptest::prop_assert_eq!(replay_bound_gate_history(&delegate_journal)?.len(), 2);
    Ok(())
}

#[test]
fn foreign_role_approval_is_rejected_and_gate_stays_pending()
-> proptest::test_runner::TestCaseResult {
    let gate = bound_gate()?;
    let mut foreign = input(GateDecision::Approve)?;
    foreign.approver_role = ApproverRole::new("viewer".to_string())
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("viewer role invalid"))?;
    let err = evaluate_bound_decision(
        &gate,
        OPENED_AT_MS,
        OPENING_SEQ,
        &person("bob")?,
        OperatorTrust::LocalSocketClaim,
        &foreign,
    )
    .err()
    .ok_or_else(|| {
        proptest::test_runner::TestCaseError::fail("foreign-role approval was accepted")
    })?;
    proptest::prop_assert_eq!(
        err,
        GateError::WrongRole {
            required: "deploy-approver".to_string(),
            actual: "viewer".to_string(),
        }
    );
    let journal = opened_journal(&gate)?;
    assert_opening_still_pending(&journal)?;
    proptest::prop_assert_eq!(replay_bound_gate_history(&journal)?.len(), 0);
    Ok(())
}

#[test]
fn zero_binding_is_rejected_at_decision_and_recovery() -> proptest::test_runner::TestCaseResult {
    let mut zero_artifact = bound_gate()?;
    zero_artifact.binding.artifact_digest = GateDigest::ZERO;
    let mut zero_policy = bound_gate()?;
    zero_policy.binding.policy_digest = GateDigest::ZERO;
    let mut zero_input = bound_gate()?;
    zero_input.binding.input_digest = GateDigest::ZERO;
    let mut zero_attempt = bound_gate()?;
    zero_attempt.binding.attempt = 0;

    for invalid in [zero_artifact, zero_policy, zero_input, zero_attempt] {
        proptest::prop_assert_eq!(
            evaluate_bound_decision(
                &invalid,
                OPENED_AT_MS,
                OPENING_SEQ,
                &person("bob")?,
                OperatorTrust::InProcessCaller,
                &input(GateDecision::Approve)?,
            )
            .err(),
            Some(GateError::InvalidGate)
        );
        let opened = bound_gate_opened_event(
            invalid.clone(),
            0,
            person("bob")?,
            vb_storage::EventSeq::new(1),
        );
        let slice = std::slice::from_ref(&opened);
        proptest::prop_assert!(matches!(
            reconstruct_bound_open_gates(slice),
            Err(GateError::InvalidGate)
        ));
        proptest::prop_assert_eq!(
            replay_bound_gate_history(slice).err(),
            Some(GateError::InvalidGate)
        );
    }
    Ok(())
}

#[test]
fn delegate_rejects_invalid_target_on_evaluation_and_replay()
-> proptest::test_runner::TestCaseResult {
    let gate = bound_gate()?;
    for bad_target in [
        ApproverId {
            value: String::new(),
        },
        ApproverId {
            value: "a".repeat(129),
        },
    ] {
        let mut delegation = input(GateDecision::Delegate)?;
        delegation.delegated_to = Some(bad_target);
        let err = evaluate_bound_decision(
            &gate,
            OPENED_AT_MS,
            OPENING_SEQ,
            &person("bob")?,
            OperatorTrust::InProcessCaller,
            &delegation,
        )
        .err()
        .ok_or_else(|| {
            proptest::test_runner::TestCaseError::fail("invalid delegation target was accepted")
        })?;
        proptest::prop_assert_eq!(err, GateError::InvalidApprover);
    }

    let mut valid_delegation = input(GateDecision::Delegate)?;
    valid_delegation.delegated_to = Some(person("carol")?);
    let base = evaluate_bound_decision(
        &gate,
        OPENED_AT_MS,
        OPENING_SEQ,
        &person("bob")?,
        OperatorTrust::InProcessCaller,
        &valid_delegation,
    )?;

    let mut forged_empty = base.clone();
    forged_empty.record.delegated_to = Some(ApproverId {
        value: String::new(),
    });
    let mut empty_journal = opened_journal(&gate)?;
    empty_journal.push(bound_gate_decision_event(
        gate.gate.run,
        vb_storage::EventSeq::new(2),
        forged_empty,
    ));
    proptest::prop_assert_eq!(
        replay_bound_gate_history(&empty_journal),
        Err(GateError::InvalidRecord)
    );
    proptest::prop_assert!(matches!(
        reconstruct_bound_open_gates(&empty_journal),
        Err(GateError::InvalidRecord)
    ));

    let mut forged_self = base;
    forged_self.record.delegated_to = Some(person("alice")?);
    let mut self_journal = opened_journal(&gate)?;
    self_journal.push(bound_gate_decision_event(
        gate.gate.run,
        vb_storage::EventSeq::new(2),
        forged_self,
    ));
    proptest::prop_assert_eq!(
        replay_bound_gate_history(&self_journal),
        Err(GateError::DelegateTargetIsApprover)
    );
    proptest::prop_assert!(matches!(
        reconstruct_bound_open_gates(&self_journal),
        Err(GateError::DelegateTargetIsApprover)
    ));
    Ok(())
}

#[test]
fn timeout_and_legacy_decision_reject_invalid_gate_or_requester()
-> proptest::test_runner::TestCaseResult {
    let gate = bound_gate()?;
    let empty_requester = ApproverId {
        value: String::new(),
    };
    proptest::prop_assert_eq!(
        evaluate_bound_timeout(&gate, &empty_requester, OPENED_AT_MS, OPENING_SEQ, 2_000).err(),
        Some(GateError::InvalidRequester)
    );
    proptest::prop_assert_eq!(
        evaluate_timeout(&gate.gate, &empty_requester, OPENED_AT_MS, 2_000).err(),
        Some(GateError::InvalidRequester)
    );

    let mut invalid_gate = gate.gate;
    invalid_gate.id = GateId::new(0);
    proptest::prop_assert_eq!(
        evaluate_timeout(&invalid_gate, &person("bob")?, OPENED_AT_MS, 2_000).err(),
        Some(GateError::InvalidGate)
    );
    let mut decision_input = input(GateDecision::Approve)?;
    decision_input.gate = GateId::new(0);
    proptest::prop_assert_eq!(
        evaluate_decision(
            &invalid_gate,
            OPENED_AT_MS,
            &person("bob")?,
            &decision_input
        )
        .err(),
        Some(GateError::InvalidGate)
    );
    Ok(())
}
