/// Takes the retry checkpoint off a gate failure batch, whose RunFailed sits at
/// `failed_seq`. The caller compares the rest exactly.
fn pop_checkpoint(
    events: &mut Vec<RuntimeJournalEvent>,
    run: RunId,
    failed_seq: u64,
) -> proptest::test_runner::TestCaseResult {
    let Some(RuntimeJournalEvent::RetryCheckpoint {
        run: owner,
        attempt,
        payload_digest,
        payload,
        ..
    }) = events.pop()
    else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "the gate failure batch must end with its checkpoint",
        ));
    };
    proptest::prop_assert_eq!((owner, attempt), (run, 2));
    proptest::prop_assert_eq!(payload_digest, *blake3::hash(&payload).as_bytes());
    let checkpoint = crate::run_checkpoint::decode_checkpoint_payload(&payload)
        .map_err(|error| proptest::test_runner::TestCaseError::fail(error.to_string()))?;
    proptest::prop_assert_eq!(checkpoint.prior_seq, failed_seq);
    Ok(())
}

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
    proptest::prop_assert!(journal.failure_pairs()?.is_empty());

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
    let mut failures = journal.failure_pairs()?;
    for (_, _, failure) in &mut failures {
        pop_checkpoint(failure, run, seq.get() + 1)?;
    }
    let failed = RuntimeJournalEvent::RunFailed {
        run,
        attempt: before.run_attempt.get(),
    };
    proptest::prop_assert_eq!(failures, vec![(record, seq, vec![failed])]);
    Ok(())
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
    let mut failures = journal.budget_failures()?;
    for (_, failure) in &mut failures {
        pop_checkpoint(failure, run, seq.get())?;
    }
    proptest::prop_assert_eq!(failures, vec![(seq, vec![failed])]);
    proptest::prop_assert!(journal.strict_calls()?.is_empty());
    proptest::prop_assert!(journal.failure_pairs()?.is_empty());
    proptest::prop_assert_eq!(shard.open_gate_for(run), None);
    proptest::prop_assert!(shard.terminal_runs_contains(run));
    proptest::prop_assert_eq!(shard.counters().snapshot().runs_failed, 1);
    Ok(())
}
