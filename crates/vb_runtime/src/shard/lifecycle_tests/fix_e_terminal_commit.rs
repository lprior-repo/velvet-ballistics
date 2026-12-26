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
    // RunSubmitted takes one place. Two places leave room for RunFailed but not
    // for its checkpoint, and three leave room for both.
    for (places, durable) in [
        (2, vec!["RunSubmitted"]),
        (3, vec!["RunSubmitted", "RunFailed", "RetryCheckpoint"]),
    ] {
        let journal = std::sync::Arc::new(crate::journal::VolatileRuntimeJournal::with_capacity(
            std::num::NonZeroUsize::MIN.saturating_add(places - 1),
        ));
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
        let outcome = shard.fail_run_state(run, state.clone());
        let kinds: Vec<_> = journal
            .snapshot()?
            .iter()
            .map(RuntimeJournalEvent::kind)
            .collect();
        proptest::prop_assert_eq!(
            &kinds,
            &durable,
            "RunFailed must not be durable without its checkpoint"
        );
        if places == 2 {
            proptest::prop_assert_eq!(
                outcome.err(),
                Some(RuntimeError::JournalFull { capacity: 2 })
            );
            proptest::prop_assert_eq!(shard.run_state_get(run), Some(&state));
        } else {
            proptest::prop_assert!(outcome.is_ok());
            proptest::prop_assert!(shard.terminal_runs_contains(run));
        }
    }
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

/// A checked-out run whose journal sequence has no next value, so that every
/// append is refused before it reaches the journal.
#[cfg(not(kani))]
fn checked_out_run_without_sequence(
    run: RunId,
    workflow: Option<CompiledWorkflow>,
) -> Result<(Shard, crate::shard::types::RunState), proptest::test_runner::TestCaseError> {
    let mut shard = Shard::new(small_config())?;
    let workflow =
        workflow.ok_or_else(|| proptest::test_runner::TestCaseError::fail("workflow"))?;
    let mut state = crate::shard::helpers::make_run_state(workflow, run)
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("run state"))?;
    state.action_contracts =
        crate::shard::tests::test_fixtures::contracts_through(ActionId::new(0));
    state.frame.increment_executed()?;
    shard.checked_out_run_insert(run)?;
    shard.seed_journal_sequence(run, vb_storage::EventSeq::new(u64::MAX))?;
    Ok((shard, state))
}

#[cfg(not(kani))]
#[test]
fn refused_finish_gives_the_run_back() -> proptest::test_runner::TestCaseResult {
    let run = RunId::new(80_105);
    let (mut shard, state) = checked_out_run_without_sequence(run, two_slot_workflow())?;
    let counters = shard.counters().snapshot();
    proptest::prop_assert!(shard.finish_run(run, state.clone()).is_err());
    proptest::prop_assert_eq!(shard.run_state_get(run), Some(&state));
    proptest::prop_assert!(!shard.checked_out_run_contains(run));
    proptest::prop_assert_eq!(shard.counters().snapshot(), counters);
    Ok(())
}

#[cfg(not(kani))]
#[test]
fn refused_action_schedule_gives_the_run_back() -> proptest::test_runner::TestCaseResult {
    let run = RunId::new(80_106);
    let (mut shard, state) = checked_out_run_without_sequence(run, suspended_workflow())?;
    let ticket = ActionTicket {
        run,
        step: StepIdx::ZERO,
        seq: SeqNo::new(0),
        action: ActionId::new(0),
        run_attempt: 1,
        attempt: 1,
        idempotency_key: 0,
        capacity: 1,
        fencing_token: 1,
    };
    proptest::prop_assert!(shard.await_action(run, state.clone(), ticket).is_err());
    proptest::prop_assert_eq!(shard.run_state_get(run), Some(&state));
    proptest::prop_assert!(!shard.checked_out_run_contains(run));
    proptest::prop_assert_eq!(shard.pending_action_get(run), None);
    Ok(())
}

#[cfg(not(kani))]
#[test]
fn refused_ask_schedule_leaves_the_step_counter() -> proptest::test_runner::TestCaseResult {
    let run = RunId::new(80_107);
    let (mut shard, state) = checked_out_run_without_sequence(run, ask_workflow())?;
    let counters = shard.counters().snapshot();
    proptest::prop_assert!(
        shard
            .await_timer(run, state.clone(), PendingTimerKind::Ask)
            .is_err()
    );
    proptest::prop_assert_eq!(shard.run_state_get(run), Some(&state));
    proptest::prop_assert_eq!(shard.pending_timer_get(run), None);
    proptest::prop_assert_eq!(shard.counters().snapshot(), counters);
    Ok(())
}

#[cfg(not(kani))]
#[test]
fn durable_finish_cleanup_completes_when_terminal_membership_refuses()
-> proptest::test_runner::TestCaseResult {
    let run = RunId::new(80_108);
    let (mut shard, state) = checked_out_run_without_sequence(run, two_slot_workflow())?;
    shard.charge_admission_quota(run, None, 7)?;
    shard.max_active_runs = 0;
    proptest::prop_assert!(shard.finish_run_after_journaled(run, state).is_err());
    proptest::prop_assert!(!shard.checked_out_run_contains(run));
    proptest::prop_assert_eq!(shard.global_cost_usage(), 0);
    proptest::prop_assert_eq!(shard.runtime_state_get(run), None);
    proptest::prop_assert_eq!(shard.journal_seq_get(run), None);
    Ok(())
}

/// A finished step must not run again, so its run fails without a checkpoint
/// and the shard says why.
#[cfg(not(kani))]
#[test]
fn failure_on_a_succeeded_step_names_the_missing_retry() -> proptest::test_runner::TestCaseResult {
    let journal = std::sync::Arc::new(crate::journal::VolatileRuntimeJournal::new());
    let shared: SharedRuntimeJournal = journal.clone();
    let mut shard = Shard::new_with_journal(small_config(), shared)?;
    let run = RunId::new(80_109);
    let workflow = two_slot_workflow()
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("two-slot workflow"))?;
    let digest = workflow.digest();
    let mut state = crate::shard::helpers::make_run_state(workflow, run)
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("run state"))?;
    state.admission = Some(RunAdmission::new(
        digest,
        run,
        CapabilitySet::empty(),
        vb_core::policy::RuntimePolicy::Relaxed,
    ));
    state.frame.mark_succeeded(StepIdx::ZERO)?;
    shard.checked_out_run_insert(run)?;
    shard.fail_run_state(run, state)?;
    proptest::prop_assert_eq!(
        journal.snapshot()?,
        vec![RuntimeJournalEvent::RunFailed { run, attempt: 1 }]
    );
    proptest::prop_assert_eq!(
        shard.retry_withheld(run),
        Some(crate::shard::RetryWithheld::StepNotRetryable)
    );
    shard.terminal_runs_remove(run);
    proptest::prop_assert_eq!(shard.retry_withheld(run), None, "a new run starts clean");
    Ok(())
}

/// The table of reasons is as large as the shard. A refused failure must not
/// drop the reason of an earlier run to make room for its own.
#[cfg(not(kani))]
#[test]
fn refused_failure_keeps_the_reason_of_an_earlier_run() -> proptest::test_runner::TestCaseResult {
    use crate::shard::RetryWithheld::NoAdmission;
    let config = ShardConfig {
        max_active_runs: 1,
        ..small_config()
    };
    let mut shard = Shard::new(config)?;
    let (earlier, later) = (RunId::new(80_110), RunId::new(80_111));
    let state = |run| {
        two_slot_workflow()
            .and_then(|workflow| crate::shard::helpers::make_run_state(workflow, run))
            .ok_or_else(|| proptest::test_runner::TestCaseError::fail("run state"))
    };
    shard.checked_out_run_insert(earlier)?;
    shard.fail_run_state(earlier, state(earlier)?)?;
    proptest::prop_assert_eq!(shard.retry_withheld(earlier), Some(NoAdmission));

    shard.checked_out_run_insert(later)?;
    shard.seed_journal_sequence(later, vb_storage::EventSeq::new(u64::MAX - 1))?;
    shard.journal = std::sync::Arc::new(ToggleRefusingJournal::new(true));
    proptest::prop_assert!(shard.fail_run_state(later, state(later)?).is_err());
    proptest::prop_assert_eq!(shard.retry_withheld(earlier), Some(NoAdmission));
    proptest::prop_assert_eq!(shard.retry_withheld(later), None);

    shard.journal = std::sync::Arc::new(crate::journal::VolatileRuntimeJournal::new());
    let retried = shard.take_run_state(later)?;
    shard.fail_run_state(later, retried)?;
    proptest::prop_assert_eq!(shard.retry_withheld(earlier), None);
    proptest::prop_assert_eq!(shard.retry_withheld(later), Some(NoAdmission));
    Ok(())
}
