#[test]
fn bound_more_evidence_keeps_gate_and_original_deadline() -> proptest::test_runner::TestCaseResult {
    let run = RunId::new(94006);
    let _clock = crate::shard::helpers::timer::install_wall_clock_millis_guard(1_000);
    let (mut shard, journal) = make_shard(run)?;
    let mut more = input(GateDecision::RequestMoreEvidence)?;
    more.decided_at_ms = 1_000;
    shard.enqueue(ShardCommand::SubmitBoundGateDecision {
        run,
        input: more,
        operator_trust: OperatorTrust::InProcessCaller,
    })?;
    shard.tick()?;
    proptest::prop_assert!(shard.bound_open_gates.contains_key(&GateId::new(7)));
    proptest::prop_assert_eq!(shard.runtime_state_get(run), Some(RuntimeState::Resumable));
    let mut late = input(GateDecision::Approve)?;
    late.decided_at_ms = 1_001;
    crate::shard::helpers::timer::install_wall_clock_millis_for_test(1_001);
    shard.enqueue(ShardCommand::SubmitBoundGateDecision {
        run,
        input: late,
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
                source: crate::manual_gate::GateError::DecisionAfterTimeout { .. }
            }
        ),
        "assertion failed: {}",
        stringify!(matches!(
            err,
            RuntimeError::GateEvaluationFailed {
                source: crate::manual_gate::GateError::DecisionAfterTimeout { .. }
            }
        ))
    );
    proptest::prop_assert_eq!(
        journal.decisions()?.len(),
        1,
        "late decision is not journaled"
    );
    proptest::prop_assert!(shard.bound_open_gates.contains_key(&GateId::new(7)));
    Ok(())
}

#[test]
fn bound_decision_before_opening_is_rejected_before_journal()
-> proptest::test_runner::TestCaseResult {
    let run = RunId::new(94032);
    let _clock = crate::shard::helpers::timer::install_wall_clock_millis_guard(1_000);
    let (mut shard, journal) = running_shard(run)
        .map_err(|error| proptest::test_runner::TestCaseError::fail(error.to_string()))?;
    shard.enqueue(ShardCommand::OpenBoundGate {
        gate: bound_gate_for_state(&shard, run)?,
        opened_at_ms: 500,
        requester: person("bob")?,
    })?;
    shard.tick()?;
    let mut early = input(GateDecision::Approve)?;
    early.decided_at_ms = 499;
    shard.enqueue(ShardCommand::SubmitBoundGateDecision {
        run,
        input: early,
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
                source: crate::manual_gate::GateError::DecisionBeforeOpen {
                    opened_at_ms: 500,
                    decided_at_ms: 499,
                }
            }
        ),
        "assertion failed: {}",
        stringify!(matches!(
            err,
            RuntimeError::GateEvaluationFailed {
                source: crate::manual_gate::GateError::DecisionBeforeOpen {
                    opened_at_ms: 500,
                    decided_at_ms: 499,
                }
            }
        ))
    );
    proptest::prop_assert_eq!(
        journal.decisions()?.len(),
        0,
        "pre-open decision is not journaled"
    );
    proptest::prop_assert!(shard.bound_open_gates.contains_key(&GateId::new(7)));
    Ok(())
}

#[test]
fn bound_delegate_restricts_next_approver() -> proptest::test_runner::TestCaseResult {
    let run = RunId::new(94007);
    let _clock = crate::shard::helpers::timer::install_wall_clock_millis_guard(1_000);
    let (mut shard, journal) = make_shard(run)?;
    let mut delegate = input(GateDecision::Delegate)?;
    delegate.delegated_to = Some(person("carol")?);
    shard.enqueue(ShardCommand::SubmitBoundGateDecision {
        run,
        input: delegate,
        operator_trust: OperatorTrust::InProcessCaller,
    })?;
    shard.tick()?;
    let wrong = input(GateDecision::Approve)?;
    shard.enqueue(ShardCommand::SubmitBoundGateDecision {
        run,
        input: wrong,
        operator_trust: OperatorTrust::InProcessCaller,
    })?;
    let err = shard
        .tick()
        .err()
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("expected error"))?;
    proptest::prop_assert!(
        matches!(err, RuntimeError::GateWrongDelegate { .. }),
        "assertion failed: {}",
        stringify!(matches!(err, RuntimeError::GateWrongDelegate { .. }))
    );
    proptest::prop_assert_eq!(
        journal.decisions()?.len(),
        1,
        "wrong-delegate approval is not journaled"
    );
    proptest::prop_assert!(shard.bound_open_gates.contains_key(&GateId::new(7)));
    let mut right = input(GateDecision::Approve)?;
    right.approver = person("carol")?;
    shard.enqueue(ShardCommand::SubmitBoundGateDecision {
        run,
        input: right,
        operator_trust: OperatorTrust::InProcessCaller,
    })?;
    shard.tick()?;
    proptest::prop_assert!(!shard.bound_open_gates.contains_key(&GateId::new(7)));
    Ok(())
}

#[test]
fn bound_timeout_escalation_fails_run_without_trust_or_receipt()
-> proptest::test_runner::TestCaseResult {
    let run = RunId::new(94008);
    let (mut shard, journal) = make_shard(run)?;
    shard.enqueue(ShardCommand::EscalateBoundGate {
        run,
        gate: GateId::new(7),
        now_ms: 1_001,
    })?;
    shard.tick()?;
    let decisions = journal.decisions()?;
    let record = decisions.first().ok_or_else(|| {
        proptest::test_runner::TestCaseError::fail("expected one escalation record")
    })?;
    proptest::prop_assert_eq!(record.record.outcome, GateOutcome::Escalated);
    proptest::prop_assert_eq!(record.operator_trust, None);
    proptest::prop_assert_eq!(record.bound_receipt.as_ref(), None);
    proptest::prop_assert!(!shard.run_state_contains(run));
    proptest::prop_assert!(shard.terminal_runs_contains(run));
    proptest::prop_assert!(!shard.bound_open_gates.contains_key(&GateId::new(7)));
    proptest::prop_assert_eq!(journal.run_failed_count(run)?, 1);
    Ok(())
}

#[test]
fn bound_break_glass_requires_evidence_before_journal() -> proptest::test_runner::TestCaseResult {
    let run = RunId::new(94003);
    let _clock = crate::shard::helpers::timer::install_wall_clock_millis_guard(1_000);
    let (mut shard, journal) = make_shard(run)?;
    let mut break_glass = input(GateDecision::BreakGlass)?;
    break_glass.break_glass_justification = Some("prod is down".to_string());
    break_glass.evidence_shown = false;
    shard.enqueue(ShardCommand::SubmitBoundGateDecision {
        run,
        input: break_glass,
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
                source: crate::manual_gate::GateError::EvidenceNotShown
            }
        ),
        "assertion failed: {}",
        stringify!(matches!(
            err,
            RuntimeError::GateEvaluationFailed {
                source: crate::manual_gate::GateError::EvidenceNotShown
            }
        ))
    );
    proptest::prop_assert_eq!(journal.decisions()?.len(), 0);
    proptest::prop_assert!(shard.bound_open_gates.contains_key(&GateId::new(7)));
    Ok(())
}

#[test]
fn open_bound_gate_rejects_zero_attempt_before_journal() -> proptest::test_runner::TestCaseResult {
    let run = RunId::new(94030);
    let (shard, journal) = running_shard(run)
        .map_err(|error| proptest::test_runner::TestCaseError::fail(error.to_string()))?;
    let mut gate = bound_gate(run)?;
    gate.binding.attempt = 0;
    let err = shard
        .enqueue(ShardCommand::OpenBoundGate {
            gate,
            opened_at_ms: 0,
            requester: person("bob")?,
        })
        .err()
        .ok_or_else(|| {
            proptest::test_runner::TestCaseError::fail("zero attempt must be rejected at enqueue")
        })?;
    proptest::prop_assert!(matches!(err, RuntimeError::InvalidGateOpenedRecord));
    proptest::prop_assert_eq!(shard.command_queue_len(), 0);
    proptest::prop_assert_eq!(journal.opened()?.len(), 0);
    proptest::prop_assert_eq!(shard.runtime_state_get(run), Some(RuntimeState::Running));
    proptest::prop_assert_eq!(shard.bound_open_gates.len(), 0);
    Ok(())
}

#[test]
fn open_bound_gate_rejects_deadline_overflow_at_max_opened_at_before_journal()
-> proptest::test_runner::TestCaseResult {
    let run = RunId::new(94031);
    let (shard, journal) = running_shard(run)
        .map_err(|error| proptest::test_runner::TestCaseError::fail(error.to_string()))?;
    let err = shard
        .enqueue(ShardCommand::OpenBoundGate {
            gate: bound_gate(run)?,
            opened_at_ms: u64::MAX,
            requester: person("bob")?,
        })
        .err()
        .ok_or_else(|| {
            proptest::test_runner::TestCaseError::fail(
                "deadline overflow must be rejected at enqueue",
            )
        })?;
    proptest::prop_assert!(
        matches!(
            err,
            RuntimeError::GateEvaluationFailed {
                source: crate::manual_gate::GateError::DeadlineOverflow,
            }
        ),
        "assertion failed: {}",
        stringify!(matches!(
            err,
            RuntimeError::GateEvaluationFailed {
                source: crate::manual_gate::GateError::DeadlineOverflow,
            }
        ))
    );
    proptest::prop_assert_eq!(shard.command_queue_len(), 0);
    proptest::prop_assert_eq!(journal.opened()?.len(), 0);
    proptest::prop_assert_eq!(shard.bound_open_gates.len(), 0);
    Ok(())
}

#[test]
fn bound_decision_stamped_after_runtime_clock_is_rejected_by_precheck()
-> proptest::test_runner::TestCaseResult {
    let run = RunId::new(94041);
    let (shard, journal) = make_shard(run)?;
    let _clock = crate::shard::helpers::timer::install_wall_clock_millis_guard(999);
    let mut future = input(GateDecision::Approve)?;
    future.decided_at_ms = 1_000;
    let err = shard
        .validate_open_bound_gate_decision(run, &future)
        .err()
        .ok_or_else(|| {
            proptest::test_runner::TestCaseError::fail(
                "future-stamped decision must be rejected by the fail-fast precheck",
            )
        })?;
    proptest::prop_assert!(
        matches!(
            err,
            RuntimeError::GateEvaluationFailed {
                source: crate::manual_gate::GateError::TimestampFromFuture {
                    timestamp_ms: 1_000,
                    clock_ms: 999,
                }
            }
        ),
        "assertion failed: {}",
        stringify!(matches!(
            err,
            RuntimeError::GateEvaluationFailed {
                source: crate::manual_gate::GateError::TimestampFromFuture {
                    timestamp_ms: 1_000,
                    clock_ms: 999,
                }
            }
        ))
    );
    proptest::prop_assert_eq!(shard.command_queue_len(), 0);
    proptest::prop_assert_eq!(
        journal.decisions()?.len(),
        0,
        "future-stamped decision is not journaled"
    );
    proptest::prop_assert!(shard.bound_open_gates.contains_key(&GateId::new(7)));
    Ok(())
}

#[test]
fn bound_decision_stamped_exactly_at_runtime_clock_passes_enqueue_check()
-> proptest::test_runner::TestCaseResult {
    let run = RunId::new(94042);
    let (shard, _journal) = make_shard(run)?;
    let _clock = crate::shard::helpers::timer::install_wall_clock_millis_guard(1_000);
    let mut at_clock = input(GateDecision::Approve)?;
    at_clock.decided_at_ms = 1_000;
    shard.validate_open_bound_gate_decision(run, &at_clock)?;
    Ok(())
}

#[test]
fn bound_escalation_stamped_in_future_is_rejected_before_journal()
-> proptest::test_runner::TestCaseResult {
    let run = RunId::new(94030);
    let (shard, journal) = make_shard(run)?;
    proptest::prop_assert!(
        matches!(
            shard.enqueue(ShardCommand::EscalateBoundGate {
                run,
                gate: GateId::new(7),
                now_ms: u64::MAX,
            }),
            Err(RuntimeError::GateEvaluationFailed {
                source: crate::manual_gate::GateError::TimestampFromFuture { .. }
            })
        ),
        "assertion failed: {}",
        stringify!(matches!(
            shard.enqueue(ShardCommand::EscalateBoundGate {
                run,
                gate: GateId::new(7),
                now_ms: u64::MAX,
            }),
            Err(RuntimeError::GateEvaluationFailed {
                source: crate::manual_gate::GateError::TimestampFromFuture { .. }
            })
        ))
    );
    proptest::prop_assert_eq!(journal.decisions()?.len(), 0);
    proptest::prop_assert!(shard.bound_open_gates.contains_key(&GateId::new(7)));
    proptest::prop_assert!(shard.run_state_contains(run));
    Ok(())
}
