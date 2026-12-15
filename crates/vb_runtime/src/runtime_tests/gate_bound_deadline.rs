type TestResult = Result<(), Box<dyn std::error::Error>>;

fn assert_open_rejected_as_deadline_overflow(
    run: RunId,
    opening_ms: impl Fn(u64) -> Option<u64>,
) -> proptest::test_runner::TestCaseResult {
    let shard_count = NonZeroUsize::new(1)
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("one shard"))?;
    let journal = GateDecisionTestJournal::shared();
    let mut runtime = Runtime::new(shard_count, runtime_config(), journal.clone())?;
    let workflow = gate_chain_workflow()
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("chain workflow must compile"))?;
    proptest::prop_assert_eq!(runtime.submit_compiled(run, workflow), Ok(()));
    proptest::prop_assert_eq!(runtime.tick_all(), Ok(true));
    let policy_digest = WorkflowDigest::from_bytes([5; 32]);
    let shard = runtime
        .shards
        .first_mut()
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("single shard"))?;
    let state = shard
        .run_state_get_mut(run)
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("submitted run state"))?;
    let admission = state
        .admission
        .take()
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("run admission"))?;
    state.admission =
        Some(admission.with_policy_pin(vb_storage::RunPolicyPin::Pinned(policy_digest)));
    let gate = bound_gate_fixture(&runtime, run, 7)?;
    let opening = opening_ms(gate.gate.timeout_ms)
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("opening fits u64"))?;
    let queued_before = runtime
        .shards
        .first()
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("single shard"))?
        .command_queue_len();
    proptest::prop_assert_eq!(
        runtime.open_bound_gate(run, gate, opening, gate_person("bob")?),
        Err(RuntimeError::GateEvaluationFailed {
            source: crate::manual_gate::GateError::DeadlineOverflow,
        })
    );
    proptest::prop_assert!(
        journal
            .bound_opened
            .lock()
            .map_err(|_| "journal lock poisoned")
            .map_err(proptest::test_runner::TestCaseError::fail)?
            .is_empty()
    );
    let shard = runtime
        .shards
        .first()
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("single shard"))?;
    proptest::prop_assert_eq!(shard.command_queue_len(), queued_before);
    proptest::prop_assert_eq!(shard.runtime_state_get(run), Some(RuntimeState::Running));
    proptest::prop_assert!(shard.pending_action_get(run).is_none());
    proptest::prop_assert_eq!(shard.open_gate_for(run), None);
    Ok(())
}

fn exact_fit_runtime(
    run: RunId,
) -> Result<(Runtime, Arc<GateDecisionTestJournal>), proptest::test_runner::TestCaseError> {
    let shard_count = NonZeroUsize::new(1)
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("one shard"))?;
    let journal = GateDecisionTestJournal::shared();
    let mut runtime = Runtime::new(shard_count, runtime_config(), journal.clone())?;
    let workflow = gate_chain_workflow()
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("chain workflow must compile"))?;
    proptest::prop_assert_eq!(runtime.submit_compiled(run, workflow), Ok(()));
    proptest::prop_assert_eq!(runtime.tick_all(), Ok(true));
    let policy_digest = WorkflowDigest::from_bytes([5; 32]);
    let shard = runtime
        .shards
        .first_mut()
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("single shard"))?;
    let state = shard
        .run_state_get_mut(run)
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("submitted run state"))?;
    let admission = state
        .admission
        .take()
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("run admission"))?;
    state.admission =
        Some(admission.with_policy_pin(vb_storage::RunPolicyPin::Pinned(policy_digest)));
    let limit_ms = state
        .admission
        .as_ref()
        .and_then(|admission| admission.budget())
        .map(|budget| budget.max_run_time_seconds)
        .and_then(|seconds| seconds.checked_mul(1_000))
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("run lifetime budget"))?;
    state.run_started_millis = Some(
        u64::MAX
            .checked_sub(limit_ms)
            .ok_or_else(|| proptest::test_runner::TestCaseError::fail("lifetime fits u64"))?,
    );
    Ok((runtime, journal))
}

#[test]
fn runtime_open_bound_gate_rejects_deadline_overflow_before_suspending()
-> proptest::test_runner::TestCaseResult {
    assert_open_rejected_as_deadline_overflow(RunId::new(93106), |_| Some(u64::MAX))
}

#[test]
fn runtime_open_bound_gate_rejects_one_past_deadline_overflow_before_suspending()
-> proptest::test_runner::TestCaseResult {
    assert_open_rejected_as_deadline_overflow(RunId::new(93108), |timeout_ms| {
        u64::MAX
            .checked_sub(timeout_ms)
            .and_then(|latest| latest.checked_add(1))
    })
}

#[test]
fn runtime_open_bound_gate_accepts_exact_deadline_fit() -> proptest::test_runner::TestCaseResult {
    let run = RunId::new(93107);
    let (mut runtime, _journal) = exact_fit_runtime(run)?;
    let gate = bound_gate_fixture(&runtime, run, 7)?;
    let timeout_ms = gate.gate.timeout_ms;
    let exact_clock_ms = u64::MAX
        .checked_sub(timeout_ms)
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("timeout fits u64"))?;
    let _clock = crate::shard::helpers::timer::install_wall_clock_millis_guard(exact_clock_ms);
    let queued_before = runtime
        .shards
        .first()
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("single shard"))?
        .command_queue_len();
    proptest::prop_assert_eq!(
        runtime.open_bound_gate(run, gate, exact_clock_ms, gate_person("bob")?),
        Ok(())
    );
    let shard = runtime
        .shards
        .first()
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("single shard"))?;
    proptest::prop_assert_eq!(
        shard.command_queue_len(),
        queued_before
            .checked_add(1)
            .ok_or_else(|| proptest::test_runner::TestCaseError::fail("queue length fits usize"))?
    );
    proptest::prop_assert_eq!(shard.runtime_state_get(run), Some(RuntimeState::Running));
    proptest::prop_assert_eq!(runtime.tick_all(), Ok(true));
    let shard = runtime
        .shards
        .first()
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("single shard"))?;
    proptest::prop_assert_eq!(shard.runtime_state_get(run), Some(RuntimeState::Resumable));
    proptest::prop_assert!(shard.open_gate_for(run).is_some());
    Ok(())
}

#[test]
fn runtime_submit_bound_gate_decision_approves_at_exact_deadline()
-> proptest::test_runner::TestCaseResult {
    let run = RunId::new(93109);
    let (mut runtime, journal) = exact_fit_runtime(run)?;
    let gate = bound_gate_fixture(&runtime, run, 7)?;
    let exact_clock_ms = u64::MAX
        .checked_sub(gate.gate.timeout_ms)
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("timeout fits u64"))?;
    {
        let _clock = crate::shard::helpers::timer::install_wall_clock_millis_guard(exact_clock_ms);
        proptest::prop_assert_eq!(
            runtime.open_bound_gate(run, gate, exact_clock_ms, gate_person("bob")?),
            Ok(())
        );
        proptest::prop_assert_eq!(runtime.tick_all(), Ok(true));
    }
    let _clock = crate::shard::helpers::timer::install_wall_clock_millis_guard(u64::MAX);
    let input = GateDecisionInput {
        decided_at_ms: u64::MAX,
        ..gate_input_fixture(7, GateDecision::Approve)?
    };
    proptest::prop_assert_eq!(runtime.submit_bound_gate_decision(run, input), Ok(()));
    proptest::prop_assert_eq!(runtime.tick_all(), Ok(true));
    let shard = runtime
        .shards
        .first()
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("single shard"))?;
    proptest::prop_assert_eq!(shard.open_gate_for(run), None);
    let decisions = journal.bound_decisions()?;
    proptest::prop_assert_eq!(decisions.len(), 1);
    let decision = decisions
        .first()
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("bound decision recorded"))?;
    proptest::prop_assert_eq!(decision.record.outcome, GateOutcome::Approved);
    Ok(())
}
