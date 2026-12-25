#[cfg(not(kani))]
#[test]
fn failed_run_counts_its_executed_steps() -> proptest::test_runner::TestCaseResult {
    let mut shard = Shard::new(small_config())?;
    let run = RunId::new(80_101);
    let workflow = two_slot_workflow()
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("two-slot workflow"))?;
    let mut state = crate::shard::helpers::make_run_state(workflow, run)
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("run state"))?;
    for _ in 0..3 {
        state.frame.increment_executed().map_err(|error| {
            proptest::test_runner::TestCaseError::fail(format!("increment failed: {error:?}"))
        })?;
    }
    shard.checked_out_run_insert(run)?;
    shard.fail_run_state_after_journaled(run, state)?;
    proptest::prop_assert_eq!(shard.counters().snapshot().steps_executed, 3);
    Ok(())
}

#[cfg(not(kani))]
#[test]
fn refused_lifetime_expiry_gives_the_run_state_back() -> proptest::test_runner::TestCaseResult {
    let journal = std::sync::Arc::new(crate::journal::VolatileRuntimeJournal::new());
    let shared: SharedRuntimeJournal = journal.clone();
    let mut shard = Shard::new_with_journal(small_config(), shared)?;
    let run = RunId::new(80_102);
    let workflow = two_slot_workflow()
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("two-slot workflow"))?;
    let digest = workflow.digest();
    let mut state = crate::shard::helpers::make_run_state(workflow, run)
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("run state"))?;
    let mut budget = run_time_budget(10);
    budget.max_journal_bytes_total = 1;
    state.admission = Some(RunAdmission::with_budget(
        digest,
        run,
        CapabilitySet::empty(),
        vb_core::policy::RuntimePolicy::Relaxed,
        budget,
    ));
    shard.checked_out_run_insert(run)?;
    shard.run_state_insert(run, state)?;
    shard.seed_journal_sequence(run, vb_storage::EventSeq::new(u64::MAX))?;
    let result = shard.apply_lifetime_expiry(run, 10);
    proptest::prop_assert!(result.is_err(), "the fallback append must be refused");
    proptest::prop_assert!(
        shard.run_state_contains(run),
        "a refused expiry must give the run state back"
    );
    proptest::prop_assert!(
        !shard.checked_out_run_contains(run),
        "a refused expiry must release the checkout"
    );
    proptest::prop_assert_eq!(shard.last_lifetime_expiry(), None);
    Ok(())
}

#[cfg(not(kani))]
#[test]
fn durable_failure_cleanup_completes_when_terminal_membership_refuses()
-> proptest::test_runner::TestCaseResult {
    let mut shard = Shard::new(small_config())?;
    let run = RunId::new(80_103);
    let workflow = two_slot_workflow()
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("two-slot workflow"))?;
    let state = crate::shard::helpers::make_run_state(workflow, run)
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("run state"))?;
    shard.checked_out_run_insert(run)?;
    shard.max_active_runs = 0;
    let result = shard.fail_run_state_after_journaled(run, state);
    proptest::prop_assert!(result.is_err(), "terminal membership must refuse");
    proptest::prop_assert!(
        !shard.checked_out_run_contains(run),
        "a durable failure must release the checkout even when membership refuses"
    );
    proptest::prop_assert_eq!(shard.counters().snapshot().runs_failed, 1);
    Ok(())
}

#[cfg(not(kani))]
#[test]
fn failed_run_and_its_checkpoint_commit_together_or_not_at_all()
-> proptest::test_runner::TestCaseResult {
    let journal = std::sync::Arc::new(crate::journal::VolatileRuntimeJournal::new());
    let shared: SharedRuntimeJournal = journal.clone();
    let mut shard = Shard::new_with_journal(small_config(), shared)?;
    let run = RunId::new(80_104);
    let workflow = two_slot_workflow()
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("two-slot workflow"))?;
    let digest = workflow.digest();
    shard.append_journal_event(RuntimeJournalEvent::RunSubmitted {
        run,
        workflow: digest,
    })?;
    let mut state = crate::shard::helpers::make_run_state(workflow, run)
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("run state"))?;
    state.store = vb_core::value_store::ValueStore::with_max_slots(
        state.workflow.resource_contract().max_slots,
    );
    state.admission = Some(RunAdmission::new(
        digest,
        run,
        CapabilitySet::empty(),
        vb_core::policy::RuntimePolicy::Relaxed,
    ));
    state.frame.mark_running(StepIdx::ZERO).map_err(|error| {
        proptest::test_runner::TestCaseError::fail(format!("mark running failed: {error:?}"))
    })?;
    shard.checked_out_run_insert(run)?;
    shard.seed_journal_sequence(run, vb_storage::EventSeq::new(u64::MAX - 1))?;
    let outcome = shard.fail_run_state(run, state);
    let checkpoint_path = outcome.is_err();
    let durable = require_snapshot(&journal).map_err(proptest::test_runner::TestCaseError::fail)?;
    proptest::prop_assert_eq!(
        durable
            .iter()
            .filter(|event| matches!(event, RuntimeJournalEvent::RunFailed { run: r, .. } if *r == run))
            .count(),
        0,
        "RunFailed must not be durable without its checkpoint (outcome error: {})",
        checkpoint_path
    );
    Ok(())
}

/// A failed run's batch now carries its retry checkpoint as the last event.
/// The events before it must match the expected failure events exactly.
#[cfg(not(kani))]
fn assert_attempted_failure_batch(
    attempted: Option<(Vec<RuntimeJournalEvent>, vb_storage::EventSeq)>,
    expected: &[RuntimeJournalEvent],
    seq: vb_storage::EventSeq,
    run: RunId,
) -> proptest::test_runner::TestCaseResult {
    let Some((events, attempted_seq)) = attempted else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "no failure batch was attempted",
        ));
    };
    proptest::prop_assert_eq!(attempted_seq, seq);
    let Some((checkpoint, prefix)) = events.split_last() else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "failure batch is empty",
        ));
    };
    proptest::prop_assert_eq!(prefix, expected);
    proptest::prop_assert!(
        matches!(
            checkpoint,
            RuntimeJournalEvent::RetryCheckpoint { run: event_run, attempt: 2, .. }
                if *event_run == run
        ),
        "the failure batch must end with the run's retry checkpoint"
    );
    Ok(())
}

