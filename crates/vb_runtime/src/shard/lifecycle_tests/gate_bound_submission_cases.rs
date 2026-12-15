use crate::shard::lifecycle::tests::journal_bytes_budget;
#[test]
fn open_bound_gate_rejects_each_zero_digest_before_journal() -> proptest::test_runner::TestCaseResult
{
    for field in 0..3 {
        let run = RunId::new(94010 + field);
        let journal = BoundJournal::shared();
        let mut shard = Shard::new_with_journal(small_config(), journal.clone())?;
        let workflow = require_workflow("chain", chain_workflow())
            .map_err(proptest::test_runner::TestCaseError::fail)?;
        shard.enqueue(ShardCommand::SubmitWithInputsAndContracts {
            run,
            workflow,
            caps: CapabilitySet::empty(),
            action_contracts: Box::from([]),
            inputs: Box::from([]),
        })?;
        shard.tick()?;
        let mut gate = bound_gate(run)?;
        match field {
            0 => gate.binding.artifact_digest = GateDigest::from_bytes([0; 32]),
            1 => gate.binding.policy_digest = GateDigest::from_bytes([0; 32]),
            _ => gate.binding.input_digest = GateDigest::from_bytes([0; 32]),
        }
        let err = shard
            .enqueue(ShardCommand::OpenBoundGate {
                gate,
                opened_at_ms: 0,
                requester: person("bob")?,
            })
            .err()
            .ok_or_else(|| {
                proptest::test_runner::TestCaseError::fail(
                    "zero digest must be rejected at enqueue",
                )
            })?;
        proptest::prop_assert!(matches!(err, RuntimeError::InvalidGateOpenedRecord));
        proptest::prop_assert_eq!(shard.command_queue_len(), 0);
        proptest::prop_assert_eq!(journal.opened()?.len(), 0);
        proptest::prop_assert_eq!(shard.runtime_state_get(run), Some(RuntimeState::Running));
        proptest::prop_assert_eq!(shard.pending_action_get(run), None);
        proptest::prop_assert_eq!(shard.bound_open_gates.len(), 0);
    }
    Ok(())
}

#[test]
fn resume_rejects_bound_gate_without_decision() -> proptest::test_runner::TestCaseResult {
    let run = RunId::new(94009);
    let (mut shard, journal) = make_shard(run)?;
    let err = shard.handle_resume(run).err().ok_or_else(|| {
        proptest::test_runner::TestCaseError::fail("bound gate must block resume")
    })?;
    proptest::prop_assert!(
        matches!(
            err,
            crate::shard::types::ResumeError::GateOpen { gate, .. } if gate == GateId::new(7)
        ),
        "assertion failed: {}",
        stringify!(matches!(
            err,
            crate::shard::types::ResumeError::GateOpen { gate, .. } if gate == GateId::new(7)
        ))
    );
    proptest::prop_assert_eq!(shard.runtime_state_get(run), Some(RuntimeState::Resumable));
    proptest::prop_assert_eq!(journal.decisions()?.len(), 0, "resume must not journal");
    proptest::prop_assert!(shard.bound_open_gates.contains_key(&GateId::new(7)));
    Ok(())
}

#[test]
fn bound_open_and_approve_journals_bound_record_and_closes_gate()
-> proptest::test_runner::TestCaseResult {
    let run = RunId::new(94001);
    let _clock = crate::shard::helpers::timer::install_wall_clock_millis_guard(1_000);
    let (mut shard, journal) = make_shard(run)?;
    proptest::prop_assert_eq!(shard.runtime_state_get(run), Some(RuntimeState::Resumable));
    proptest::prop_assert!(shard.bound_open_gates.contains_key(&GateId::new(7)));

    shard.enqueue(ShardCommand::SubmitBoundGateDecision {
        run,
        input: input(GateDecision::Approve)?,
        operator_trust: OperatorTrust::LocalSocketClaim,
    })?;
    shard.tick()?;

    let decisions = journal.decisions()?;
    proptest::prop_assert_eq!(decisions.len(), 1);
    let decision = decisions
        .first()
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("decision record missing"))?;
    proptest::prop_assert!(decision.is_structurally_valid());
    proptest::prop_assert_eq!(decision.record.outcome, GateOutcome::Approved);
    let openings = journal.opened()?;
    let opening = openings
        .first()
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("opening missing"))?
        .3;
    proptest::prop_assert_eq!(decision.opening_seq.get(), opening);
    proptest::prop_assert_eq!(
        decision
            .bound_receipt
            .as_ref()
            .ok_or_else(|| proptest::test_runner::TestCaseError::fail("receipt missing"))?
            .opening_seq
            .get(),
        opening
    );
    proptest::prop_assert_eq!(
        decision.operator_trust,
        Some(OperatorTrust::LocalSocketClaim)
    );
    proptest::prop_assert_eq!(decision.binding, bound_gate_for_state(&shard, run)?.binding);
    proptest::prop_assert!(!shard.bound_open_gates.contains_key(&GateId::new(7)));
    Ok(())
}

#[test]
fn legacy_and_bound_paths_reject_each_others_gates() -> proptest::test_runner::TestCaseResult {
    let run = RunId::new(94002);
    let (mut shard, _journal) = make_shard(run)?;
    shard.enqueue(ShardCommand::SubmitGateDecision {
        run,
        input: input(GateDecision::Approve)?,
    })?;
    let err = shard
        .tick()
        .err()
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("expected error"))?;
    proptest::prop_assert!(
        matches!(
            err,
            RuntimeError::GateEvaluationFailed {
                source: crate::manual_gate::GateError::BoundGateRequired { gate: 7 }
            }
        ),
        "assertion failed: {}",
        stringify!(matches!(
            err,
            RuntimeError::GateEvaluationFailed {
                source: crate::manual_gate::GateError::BoundGateRequired { gate: 7 }
            }
        ))
    );
    proptest::prop_assert!(shard.bound_open_gates.contains_key(&GateId::new(7)));
    let resume_error = shard.handle_resume(run).err().ok_or_else(|| {
        proptest::test_runner::TestCaseError::fail("bound gate resumed without bound decision")
    })?;
    proptest::prop_assert!(
        matches!(
            resume_error,
            crate::shard::types::ResumeError::GateOpen { gate, .. } if gate == GateId::new(7)
        ),
        "assertion failed: {}",
        stringify!(matches!(
            resume_error,
            crate::shard::types::ResumeError::GateOpen { gate, .. } if gate == GateId::new(7)
        ))
    );
    Ok(())
}

#[test]
fn bound_path_rejects_legacy_gate_without_binding() -> proptest::test_runner::TestCaseResult {
    let run = RunId::new(94004);
    let journal = BoundJournal::shared();
    let mut shard = Shard::new_with_journal(small_config(), journal)?;
    let workflow = require_workflow("chain", chain_workflow())
        .map_err(proptest::test_runner::TestCaseError::fail)?;
    shard.enqueue(ShardCommand::SubmitWithInputsAndContracts {
        run,
        workflow,
        caps: CapabilitySet::empty(),
        action_contracts: Box::from([]),
        inputs: Box::from([]),
    })?;
    shard.tick()?;
    shard.enqueue(ShardCommand::OpenGate {
        gate: bound_gate(run)?.gate,
        opened_at_ms: 0,
        requester: person("bob")?,
    })?;
    shard.tick()?;
    shard.enqueue(ShardCommand::SubmitBoundGateDecision {
        run,
        input: input(GateDecision::Approve)?,
        operator_trust: OperatorTrust::InProcessCaller,
    })?;
    let err = shard
        .tick()
        .err()
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("expected error"))?;
    proptest::prop_assert!(
        matches!(
            err,
            RuntimeError::GateEvaluationFailed {
                source: crate::manual_gate::GateError::LegacyGateWithoutBinding { gate: 7 }
            }
        ),
        "assertion failed: {}",
        stringify!(matches!(
            err,
            RuntimeError::GateEvaluationFailed {
                source: crate::manual_gate::GateError::LegacyGateWithoutBinding { gate: 7 }
            }
        ))
    );
    Ok(())
}

#[test]
fn bound_deny_fails_run_without_receipt() -> proptest::test_runner::TestCaseResult {
    let run = RunId::new(94005);
    let _clock = crate::shard::helpers::timer::install_wall_clock_millis_guard(1_000);
    let (mut shard, journal) = make_shard(run)?;
    shard.enqueue(ShardCommand::SubmitBoundGateDecision {
        run,
        input: input(GateDecision::Deny)?,
        operator_trust: OperatorTrust::InProcessCaller,
    })?;
    shard.tick()?;
    let decisions = journal.decisions()?;
    let record = decisions
        .first()
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("decision record missing"))?;
    proptest::prop_assert_eq!(record.record.outcome, GateOutcome::Denied);
    proptest::prop_assert_eq!(record.bound_receipt.as_ref(), None);
    proptest::prop_assert!(!shard.run_state_contains(run));
    proptest::prop_assert!(shard.terminal_runs_contains(run));
    proptest::prop_assert!(!shard.bound_open_gates.contains_key(&GateId::new(7)));
    proptest::prop_assert_eq!(journal.run_failed_count(run)?, 1);
    Ok(())
}
