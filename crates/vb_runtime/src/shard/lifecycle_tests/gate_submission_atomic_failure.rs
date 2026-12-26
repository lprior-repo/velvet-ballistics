#[test]
fn legacy_deny_retries_after_paired_journal_refusal() -> proptest::test_runner::TestCaseResult {
    let _clock = crate::shard::helpers::timer::install_wall_clock_millis_guard(500);
    let input = test_input(7, GateDecision::Deny)?;
    assert_legacy_gate_failure_retry(RunId::new(92007), GateOutcome::Denied, |shard, run| {
        shard.submit_gate_decision(run, input.clone())
    })
}

#[test]
fn legacy_timeout_retries_after_paired_journal_refusal() -> proptest::test_runner::TestCaseResult {
    assert_legacy_gate_failure_retry(RunId::new(92013), GateOutcome::Escalated, |shard, run| {
        shard.escalate_timed_out_gate(run, GateId::new(7), 2_000)
    })
}

fn assert_legacy_gate_failure_retry(
    run: RunId,
    outcome: GateOutcome,
    decide: impl Fn(&mut Shard, RunId) -> RuntimeResult<GateOutcomeRecord>,
) -> proptest::test_runner::TestCaseResult {
    let (mut shard, journal) = make_running_shard(run)?;
    let gate = GateId::new(7);
    open_test_gate(&mut shard, run, gate.get())?;
    let before = shard
        .run_state_get(run)
        .ok_or(RuntimeError::RunNotFound)?
        .clone();
    let seq = shard.journal_sequence_for(run);
    let quotas = shard.charged_quotas.clone();
    let usage = shard.usage_snapshot();
    let counters = shard.counters().snapshot();
    let refusal = RuntimeError::UnsupportedOperation {
        operation: "injected_legacy_gate_pair_refusal",
    };
    journal.refuse_next_failure_write(refusal.clone())?;

    proptest::prop_assert_eq!(decide(&mut shard, run), Err(refusal));
    proptest::prop_assert_eq!(shard.open_gate_for(run), Some(gate));
    proptest::prop_assert_eq!(shard.runtime_state_get(run), Some(RuntimeState::Resumable));
    proptest::prop_assert_eq!(shard.run_state_get(run), Some(&before));
    proptest::prop_assert_eq!(shard.journal_sequence_for(run), seq);
    proptest::prop_assert_eq!(&shard.charged_quotas, &quotas);
    proptest::prop_assert_eq!(shard.usage_snapshot(), usage);
    proptest::prop_assert_eq!(shard.counters().snapshot(), counters);
    proptest::prop_assert!(!shard.checked_out_run_contains(run));
    proptest::prop_assert!(!shard.terminal_runs_contains(run));
    proptest::prop_assert!(journal.gate_failures()?.is_empty());

    let record = decide(&mut shard, run)?;
    proptest::prop_assert_eq!(record.outcome, outcome);
    proptest::prop_assert_eq!(record.receipt.as_ref(), None);
    proptest::prop_assert_eq!(
        record.decision,
        (outcome == GateOutcome::Denied).then_some(GateDecision::Deny)
    );
    proptest::prop_assert_eq!(
        decide(&mut shard, run),
        Err(RuntimeError::GateNotOpen { gate })
    );
    proptest::prop_assert_eq!(shard.open_gate_for(run), None);
    proptest::prop_assert_eq!(shard.runtime_state_get(run), None);
    proptest::prop_assert!(!shard.run_state_contains(run));
    proptest::prop_assert!(!shard.checked_out_run_contains(run));
    proptest::prop_assert!(shard.terminal_runs_contains(run));
    proptest::prop_assert_eq!(shard.counters().snapshot().runs_failed, 1);
    proptest::prop_assert!(!shard.charged_quotas.contains_key(&run));
    proptest::prop_assert!(journal.strict_calls()?.is_empty());
    proptest::prop_assert!(journal.budget_failures()?.is_empty());
    let failures = journal.gate_failures()?;
    let [(decision, decision_seq, tail)] = failures.as_slice() else {
        return Err(proptest::test_runner::TestCaseError::fail(format!(
            "expected one gate failure batch, got {failures:?}"
        )));
    };
    proptest::prop_assert_eq!((decision, *decision_seq), (&record, seq));
    assert_failure_tail(tail, run, before.run_attempt.get(), seq.get() + 1)
}

#[test]
fn legacy_deny_budget_fallback_retries_after_journal_refusal()
-> proptest::test_runner::TestCaseResult {
    let _clock = crate::shard::helpers::timer::install_wall_clock_millis_guard(500);
    let run = RunId::new(92070);
    let (mut shard, journal) = make_running_shard(run)?;
    let gate = GateId::new(7);
    open_test_gate(&mut shard, run, gate.get())?;
    let state = shard.run_state_get(run).ok_or(RuntimeError::RunNotFound)?;
    let failed = RuntimeJournalEvent::RunFailed {
        run,
        attempt: state.run_attempt.get(),
    };
    let limit = state.journal_bytes_written + shard.journal_event_bytes(&failed)?;
    let state = shard
        .run_state_get_mut(run)
        .ok_or(RuntimeError::RunNotFound)?;
    let admission = state.admission.take().ok_or(RuntimeError::RunNotFound)?;
    state.admission = Some(admission.with_attached_budget(super::journal_bytes_budget(limit)));
    let before = state.clone();
    let seq = shard.journal_sequence_for(run);
    let quotas = shard.charged_quotas.clone();
    let usage = shard.usage_snapshot();
    let input = test_input(gate.get(), GateDecision::Deny)?;
    let refusal = RuntimeError::UnsupportedOperation {
        operation: "injected_gate_budget_refusal",
    };
    journal.refuse_next_failure_write(refusal.clone())?;

    proptest::prop_assert_eq!(shard.submit_gate_decision(run, input.clone()), Err(refusal));
    proptest::prop_assert_eq!(shard.open_gate_for(run), Some(gate));
    proptest::prop_assert_eq!(shard.runtime_state_get(run), Some(RuntimeState::Resumable));
    proptest::prop_assert_eq!(shard.run_state_get(run), Some(&before));
    proptest::prop_assert_eq!(shard.journal_sequence_for(run), seq);
    proptest::prop_assert_eq!(&shard.charged_quotas, &quotas);
    proptest::prop_assert_eq!(shard.usage_snapshot(), usage);
    proptest::prop_assert!(!shard.checked_out_run_contains(run));
    proptest::prop_assert!(journal.budget_failures()?.is_empty());

    proptest::prop_assert_eq!(
        shard.submit_gate_decision(run, input),
        Err(RuntimeError::GateJournalBudgetExceeded { gate })
    );
    let failures = journal.budget_failures()?;
    let [(failed_seq, tail)] = failures.as_slice() else {
        return Err(proptest::test_runner::TestCaseError::fail(format!(
            "expected one budget failure batch, got {failures:?}"
        )));
    };
    proptest::prop_assert_eq!(*failed_seq, seq);
    assert_failure_tail(tail, run, before.run_attempt.get(), seq.get())?;
    proptest::prop_assert!(journal.strict_calls()?.is_empty());
    proptest::prop_assert!(journal.gate_failures()?.is_empty());
    proptest::prop_assert_eq!(shard.open_gate_for(run), None);
    proptest::prop_assert!(shard.terminal_runs_contains(run));
    proptest::prop_assert_eq!(shard.counters().snapshot().runs_failed, 1);
    Ok(())
}
