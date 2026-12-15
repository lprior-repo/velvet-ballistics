#[test]
fn bh_shd_10_cancel_nonexistent_run_no_journal_event() -> proptest::test_runner::TestCaseResult {
    let config = small_config();
    let journal = std::sync::Arc::new(crate::journal::VolatileRuntimeJournal::new());
    let shared: SharedRuntimeJournal = journal.clone();
    let mut shard = Shard::new_with_journal(config, shared)?;
    let run = super::RunId::new(810);
    proptest::prop_assert_eq!(
        shard.enqueue(ShardCommand::Cancel { run, reason: None }),
        Ok(())
    );
    proptest::prop_assert_eq!(shard.tick(), Err(RuntimeError::RunNotFound));
    let events = journal.snapshot().unwrap_or_default();
    let cancelled_count = events
        .iter()
        .filter(|e| matches!(e, RuntimeJournalEvent::RunCancelled { run: r , reason: None, attempt: 1} if *r == run))
        .count();
    proptest::prop_assert_eq!(
        cancelled_count,
        0,
        "BH-SHD-10: no RunCancelled journal event for non-existent run"
    );
    proptest::prop_assert_eq!(shard.counters().snapshot().runs_failed, 0);
    Ok(())
}

#[test]
fn bh_shd_11_zero_step_budget_never_executes() -> proptest::test_runner::TestCaseResult {
    let config = ShardConfig {
        command_queue_capacity: 16,
        trace_capacity: 16,
        step_budget_per_tick: 0,
        max_active_runs: 4,
        max_open_gates: 1024,
        policy: vb_core::policy::RuntimePolicy::Relaxed,
    };
    let mut shard = Shard::new(config)?;
    let Some(workflow) = finished_workflow() else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let run = super::RunId::new(811);
    proptest::prop_assert_eq!(
        shard.enqueue(ShardCommand::SubmitWithContracts {
            run,
            workflow,
            caps: test_fixtures::contract_capability_for(ActionId::new(0)),
            action_contracts: test_fixtures::contracts_through(ActionId::new(0)),
        }),
        Ok(())
    );
    proptest::prop_assert_eq!(shard.tick(), Ok(true));
    proptest::prop_assert_eq!(shard.active_run_count(), 1);
    proptest::prop_assert_eq!(shard.counters().snapshot().runs_completed, 0);
    proptest::prop_assert_eq!(shard.enqueue(ShardCommand::Resume { run }), Ok(()));
    proptest::prop_assert_eq!(shard.tick(), Ok(true));
    proptest::prop_assert_eq!(shard.active_run_count(), 1);
    proptest::prop_assert_eq!(shard.counters().snapshot().runs_completed, 0);
    Ok(())
}

#[test]
fn bh_shd_12_legacy_completion_on_finished_run_errors() -> proptest::test_runner::TestCaseResult {
    let config = small_config();
    let mut shard = Shard::new(config)?;
    let Some(workflow) = finished_workflow() else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let run = super::RunId::new(812);
    proptest::prop_assert_eq!(
        shard.enqueue(ShardCommand::SubmitWithContracts {
            run,
            workflow,
            caps: test_fixtures::contract_capability_for(ActionId::new(0)),
            action_contracts: test_fixtures::contracts_through(ActionId::new(0)),
        }),
        Ok(())
    );
    proptest::prop_assert_eq!(shard.tick(), Ok(true));
    proptest::prop_assert_eq!(shard.counters().snapshot().runs_completed, 1);
    proptest::prop_assert_eq!(
        shard.enqueue(ShardCommand::ActionCompletedLegacy {
            run,
            step: vb_core::ids::StepIdx::ZERO,
        }),
        Ok(())
    );
    proptest::prop_assert_eq!(shard.tick(), Err(RuntimeError::RunNotFound));
    Ok(())
}

#[test]
fn bh_shd_13_timer_fire_after_cancel_returns_run_not_found() -> proptest::test_runner::TestCaseResult
{
    let config = small_config();
    let mut shard = Shard::new(config)?;
    let Some(workflow) = timed_wait_then_finish_workflow() else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let run = super::RunId::new(813);
    proptest::prop_assert_eq!(
        shard.enqueue(ShardCommand::SubmitWithContracts {
            run,
            workflow,
            caps: test_fixtures::contract_capability_for(ActionId::new(0)),
            action_contracts: test_fixtures::contracts_through(ActionId::new(0)),
        }),
        Ok(())
    );
    proptest::prop_assert_eq!(shard.tick(), Ok(true));
    proptest::prop_assert_eq!(shard.pending_timer_count(), 1);
    proptest::prop_assert_eq!(
        shard.enqueue(ShardCommand::Cancel { run, reason: None }),
        Ok(())
    );
    proptest::prop_assert_eq!(shard.tick(), Ok(true));
    proptest::prop_assert_eq!(shard.pending_timer_count(), 0);
    proptest::prop_assert_eq!(shard.enqueue(invalid_timer_command(run)), Ok(()));
    proptest::prop_assert_eq!(shard.tick(), Err(RuntimeError::InvalidTimerFire));
    Ok(())
}

#[test]
fn bh_shd_14_inspect_after_immediate_completion_returns_not_found()
-> proptest::test_runner::TestCaseResult {
    let config = small_config();
    let mut shard = Shard::new(config)?;
    let Some(workflow) = finished_workflow() else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let run = super::RunId::new(814);
    proptest::prop_assert_eq!(
        shard.enqueue(ShardCommand::SubmitWithContracts {
            run,
            workflow,
            caps: test_fixtures::contract_capability_for(ActionId::new(0)),
            action_contracts: test_fixtures::contracts_through(ActionId::new(0)),
        }),
        Ok(())
    );
    proptest::prop_assert_eq!(shard.tick(), Ok(true));
    proptest::prop_assert_eq!(shard.counters().snapshot().runs_completed, 1);
    proptest::prop_assert_eq!(
        shard.enqueue(ShardCommand::Inspect {
            run,
            correlation: 1
        }),
        Ok(())
    );
    proptest::prop_assert_eq!(shard.tick(), Ok(true));
    match shard.take_inspect_response() {
        Some(InspectResponse::NotFound { run: r, .. }) => {
            proptest::prop_assert_eq!(r, run);
        }
        other => {
            let msg = format!("expected NotFound, got {other:?}");
            return Err(proptest::test_runner::TestCaseError::fail(msg));
        }
    }
    Ok(())
}

#[test]
fn shard_submit_cancel_inspect_mixed_lifecycle() -> proptest::test_runner::TestCaseResult {
    let config = ShardConfig {
        command_queue_capacity: 16,
        trace_capacity: 16,
        step_budget_per_tick: 4,
        max_active_runs: 4,
        max_open_gates: 1024,
        policy: vb_core::policy::RuntimePolicy::Relaxed,
    };
    let mut shard = Shard::new(config)?;
    let Some(wf_suspend) = suspended_workflow() else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let Some(wf_finish) = finished_workflow() else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };

    proptest::prop_assert_eq!(
        shard.enqueue(ShardCommand::SubmitWithContracts {
            run: super::RunId::new(900),
            workflow: wf_finish,
            caps: test_fixtures::contract_capability_for(ActionId::new(0)),
            action_contracts: test_fixtures::contracts_through(ActionId::new(0)),
        }),
        Ok(())
    );
    proptest::prop_assert_eq!(shard.tick(), Ok(true));

    proptest::prop_assert_eq!(
        shard.enqueue(ShardCommand::SubmitWithInputsAndContracts {
            inputs: Box::from([(vb_core::SlotIdx::ZERO, vb_core::SlotValue::I64(0))]),
            run: super::RunId::new(901),
            workflow: wf_suspend,
            caps: test_fixtures::contract_capability_for(ActionId::new(0)),
            action_contracts: test_fixtures::contracts_through(ActionId::new(0)),
        }),
        Ok(())
    );
    proptest::prop_assert_eq!(shard.tick(), Ok(true));

    proptest::prop_assert_eq!(
        shard.enqueue(ShardCommand::Cancel {
            run: super::RunId::new(901),
            reason: None
        }),
        Ok(())
    );
    proptest::prop_assert_eq!(shard.tick(), Ok(true));

    proptest::prop_assert_eq!(
        shard.enqueue(ShardCommand::Inspect {
            run: super::RunId::new(900),
            correlation: 1,
        }),
        Ok(())
    );
    proptest::prop_assert_eq!(shard.tick(), Ok(true));
    proptest::prop_assert_eq!(
        shard.take_inspect_response(),
        Some(InspectResponse::NotFound {
            run: super::RunId::new(900),
            correlation: 1,
        })
    );

    proptest::prop_assert_eq!(shard.counters().snapshot().runs_submitted, 2);
    proptest::prop_assert_eq!(shard.counters().snapshot().runs_completed, 1);
    proptest::prop_assert_eq!(shard.counters().snapshot().runs_failed, 1);
    Ok(())
}

#[test]
fn shard_submit_with_empty_inputs_matches_submit() -> proptest::test_runner::TestCaseResult {
    let config = small_config();
    let mut shard = Shard::new(config)?;
    let Some(workflow) = finished_workflow() else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let run = super::RunId::new(910);

    proptest::prop_assert_eq!(
        shard.enqueue(ShardCommand::SubmitWithInputsAndContracts {
            run,
            workflow,
            inputs: Box::from([]),
            caps: test_fixtures::contract_capability_for(ActionId::new(0)),
            action_contracts: test_fixtures::contracts_through(ActionId::new(0)),
        }),
        Ok(())
    );
    proptest::prop_assert_eq!(shard.tick(), Ok(true));
    proptest::prop_assert_eq!(shard.counters().snapshot().runs_submitted, 1);
    proptest::prop_assert_eq!(shard.counters().snapshot().runs_completed, 1);
    Ok(())
}
