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

/// Builds a checked-out run at its first step, ready to fail.
#[cfg(not(kani))]
fn terminal_replay_state(
    run: RunId,
    refuse: bool,
) -> Result<(Shard, crate::shard::types::RunState, std::sync::Arc<crate::journal::VolatileRuntimeJournal>), String> {
    let journal = std::sync::Arc::new(crate::journal::VolatileRuntimeJournal::new());
    let shared: SharedRuntimeJournal = journal.clone();
    let mut shard = Shard::new_with_journal(small_config(), shared).map_err(|e| format!("{e:?}"))?;
    let workflow = two_slot_workflow().ok_or("two-slot workflow")?;
    let digest = workflow.digest();
    shard
        .append_journal_event(RuntimeJournalEvent::RunSubmitted {
            run,
            workflow: digest,
        })
        .map_err(|e| format!("{e:?}"))?;
    let mut state = crate::shard::helpers::make_run_state(workflow.clone(), run)
        .ok_or("run state")?;
    state.store = vb_core::value_store::ValueStore::with_max_slots(
        state.workflow.resource_contract().max_slots,
    );
    state.admission = Some(RunAdmission::new(
        digest,
        run,
        CapabilitySet::empty(),
        vb_core::policy::RuntimePolicy::Relaxed,
    ));
    state
        .frame
        .mark_running(StepIdx::ZERO)
        .map_err(|e| format!("{e:?}"))?;
    if refuse {
        shard
            .seed_journal_sequence(run, vb_storage::EventSeq::new(u64::MAX - 1))
            .map_err(|e| format!("{e:?}"))?;
    }
    shard.checked_out_run_insert(run).map_err(|e| format!("{e:?}"))?;
    Ok((shard, state, journal))
}

#[cfg(not(kani))]
#[test]
fn terminal_commit_replays_tlc_commits() -> proptest::test_runner::TestCaseResult {
    let rows = include_str!("../../../tests/fixtures/terminal_commit.txt");
    let mut accepted = 0_usize;
    let mut refused = 0_usize;
    for row in rows.lines() {
        let fields: Vec<&str> = row.split('|').collect();
        let (outcome, fence) = match fields.as_slice() {
            ["commit", "accept", "committed", "TRUE", "TRUE", "TRUE", "FALSE", fence] => {
                ("accept", fence)
            }
            ["commit", "refuse", "refused", "FALSE", "FALSE", "FALSE", "TRUE", fence] => {
                ("refuse", fence)
            }
            ["cleanup", "accept", "cleaned", "FALSE", "FALSE", "FALSE"] => continue,
            _ => {
                return Err(proptest::test_runner::TestCaseError::fail(format!(
                    "unrecognised replay row: {row}"
                )));
            }
        };
        let fence: u64 = fence
            .parse()
            .map_err(|_| proptest::test_runner::TestCaseError::fail("fence is not a number"))?;
        let run = RunId::new(80_200 + u64::try_from(accepted + refused).unwrap_or(0));
        let (mut shard, state, journal) =
            terminal_replay_state(run, outcome == "refuse").map_err(proptest::test_runner::TestCaseError::fail)?;
        shard.fencing_tokens.restore(run, fence);
        let result = shard.fail_run_state(run, state);
        let durable =
            require_snapshot(&journal).map_err(proptest::test_runner::TestCaseError::fail)?;
        let failed = durable.iter().any(|event| {
            matches!(event, RuntimeJournalEvent::RunFailed { run: r, .. } if *r == run)
        });
        let checkpoint = durable.iter().any(|event| {
            matches!(event, RuntimeJournalEvent::RetryCheckpoint { run: r, .. } if *r == run)
        });
        let minted = shard
            .fencing_tokens
            .prepare_mint(run)
            .map_err(|e| proptest::test_runner::TestCaseError::fail(format!("{e:?}")))?;
        proptest::prop_assert_eq!(minted, fence + 1, "a failure must not mint a fence");
        if outcome == "accept" {
            accepted += 1;
            proptest::prop_assert!(result.is_ok(), "accepted batch must succeed");
            proptest::prop_assert!(failed && checkpoint, "accepted batch is RunFailed plus checkpoint");
            proptest::prop_assert!(!shard.checked_out_run_contains(run), "cleanup releases checkout");
            proptest::prop_assert_eq!(shard.counters().snapshot().runs_failed, 1);
        } else {
            refused += 1;
            proptest::prop_assert!(result.is_err(), "refused batch must fail");
            proptest::prop_assert!(!failed && !checkpoint, "refused batch writes nothing");
            proptest::prop_assert!(shard.run_state_contains(run), "refusal hands the state back");
            proptest::prop_assert!(!shard.checked_out_run_contains(run), "refusal releases checkout");
        }
    }
    proptest::prop_assert!(accepted > 0 && refused > 0, "fixture covers both outcomes");
    Ok(())
}
