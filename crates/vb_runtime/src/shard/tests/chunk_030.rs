#[test]
fn shard_created_with_default_config_has_expected_properties()
-> proptest::test_runner::TestCaseResult {
    let config = ShardConfig::default();
    let shard = Shard::new(config)?;
    proptest::prop_assert_eq!(shard.command_queue_capacity(), 1024);
    proptest::prop_assert_eq!(shard.active_run_count(), 0);
    proptest::prop_assert_eq!(shard.pending_timer_count(), 0);
    proptest::prop_assert_eq!(shard.is_shutting_down(), false);
    let status = shard.status();
    proptest::prop_assert_eq!(status.health, super::ShardHealth::Running);
    proptest::prop_assert_eq!(status.running, true);
    proptest::prop_assert_eq!(status.shutting_down, false);
    proptest::prop_assert_eq!(status.command_queue_capacity, 1024);
    proptest::prop_assert_eq!(status.max_active_runs, 1024);
    proptest::prop_assert_eq!(status.step_budget_per_tick, 1000);
    Ok(())
}

#[test]
fn shard_created_with_custom_config_has_custom_properties() -> proptest::test_runner::TestCaseResult
{
    let config = ShardConfig {
        command_queue_capacity: 64,
        trace_capacity: 128,
        step_budget_per_tick: 500,
        max_active_runs: 16,
        max_open_gates: 1024,
        policy: vb_core::policy::RuntimePolicy::Strict,
    };
    let shard = Shard::new(config)?;
    proptest::prop_assert_eq!(shard.command_queue_capacity(), 64);
    proptest::prop_assert_eq!(shard.active_run_count(), 0);
    let status = shard.status();
    proptest::prop_assert_eq!(status.command_queue_capacity, 64);
    proptest::prop_assert_eq!(status.max_active_runs, 16);
    proptest::prop_assert_eq!(status.step_budget_per_tick, 500);
    proptest::prop_assert_eq!(status.trace_capacity, 128);
    proptest::prop_assert_eq!(
        status.runtime_policy,
        vb_core::policy::RuntimePolicy::Strict
    );
    Ok(())
}

#[test]
fn shard_config_new_rejects_zero_queue_capacity_via_validated_constructor() {
    let result = ShardConfig::new(
        0,
        4096,
        1000,
        1024,
        1,
        vb_core::policy::RuntimePolicy::Strict,
    );
    assert_eq!(
        result,
        Err(RuntimeError::CommandQueueCapacityExceeded {
            capacity: 0,
            max: super::MAX_COMMAND_QUEUE_CAPACITY,
        })
    );
}

#[test]
fn shard_config_new_rejects_exceeding_max_command_queue_capacity() {
    let too_large = super::MAX_COMMAND_QUEUE_CAPACITY.saturating_add(1);
    let result = ShardConfig::new(
        too_large,
        4096,
        1000,
        1024,
        1,
        vb_core::policy::RuntimePolicy::Strict,
    );
    assert_eq!(
        result,
        Err(RuntimeError::CommandQueueCapacityExceeded {
            capacity: too_large,
            max: super::MAX_COMMAND_QUEUE_CAPACITY,
        })
    );
}

#[test]
fn shard_config_new_rejects_zero_active_runs_via_validated_constructor() {
    let result = ShardConfig::new(
        1024,
        4096,
        1000,
        0,
        1,
        vb_core::policy::RuntimePolicy::Strict,
    );
    assert_eq!(result, Err(RuntimeError::ActiveRunCapacityZero));
}

#[test]
fn shard_config_new_accepts_minimal_valid_config() -> Result<(), String> {
    let result = ShardConfig::new(1, 1, 1, 1, 1, vb_core::policy::RuntimePolicy::Relaxed);
    assert_eq!(result.is_ok(), true);
    let config = match result {
        Ok(c) => c,
        Err(error) => return Err(format!("setup: {error:?}")),
    };
    assert_eq!(config.command_queue_capacity, 1);
    assert_eq!(config.max_active_runs, 1);
    assert_eq!(config.max_open_gates, 1);
    Ok(())
}

#[test]
fn shard_config_new_accepts_maximum_capacity_limit() {
    let result = ShardConfig::new(
        super::MAX_COMMAND_QUEUE_CAPACITY,
        4096,
        1000,
        1,
        1,
        vb_core::policy::RuntimePolicy::Relaxed,
    );
    assert_eq!(result.is_ok(), true);
}

#[test]
fn shard_status_reports_running_health_for_fresh_shard() -> proptest::test_runner::TestCaseResult {
    let config = small_config();
    let shard = Shard::new(config)?;
    let status = shard.status();
    proptest::prop_assert_eq!(status.health, super::ShardHealth::Running);
    proptest::prop_assert_eq!(status.running, true);
    proptest::prop_assert_eq!(status.shutting_down, false);
    proptest::prop_assert_eq!(status.active_runs, 0);
    proptest::prop_assert_eq!(status.command_queue_depth, 0);
    Ok(())
}

#[test]
fn shard_status_reports_shutting_down_after_shutdown_command()
-> proptest::test_runner::TestCaseResult {
    let config = small_config();
    let mut shard = Shard::new(config)?;
    proptest::prop_assert_eq!(shard.enqueue(ShardCommand::Shutdown), Ok(()));
    proptest::prop_assert_eq!(shard.tick(), Ok(false));
    let status = shard.status();
    proptest::prop_assert_eq!(status.health, super::ShardHealth::ShuttingDown);
    proptest::prop_assert_eq!(status.running, false);
    proptest::prop_assert_eq!(status.shutting_down, true);
    Ok(())
}

#[test]
fn shard_status_active_runs_increments_after_submitting_run()
-> proptest::test_runner::TestCaseResult {
    let config = small_config();
    let mut shard = Shard::new(config)?;
    let Some(workflow) = suspended_workflow() else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let run = super::RunId::new(9001);
    proptest::prop_assert_eq!(
        shard.enqueue(ShardCommand::SubmitWithInputsAndContracts {
            run,
            workflow,
            caps: test_fixtures::contract_capability_for(ActionId::new(0)),
            action_contracts: test_fixtures::contracts_through(ActionId::new(0)),
            inputs: Box::from([(SlotIdx::ZERO, SlotValue::I64(0))]),
        }),
        Ok(())
    );
    proptest::prop_assert_eq!(shard.tick(), Ok(true));
    proptest::prop_assert_eq!(shard.active_run_count(), 1);
    let status = shard.status();
    proptest::prop_assert_eq!(status.active_runs, 1);
    Ok(())
}

#[test]
fn shard_is_shutting_down_returns_false_before_shutdown_command()
-> proptest::test_runner::TestCaseResult {
    let config = small_config();
    let mut shard = Shard::new(config)?;
    proptest::prop_assert_eq!(shard.is_shutting_down(), false);
    let Some(workflow) = suspended_workflow() else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    proptest::prop_assert_eq!(
        shard.enqueue(ShardCommand::SubmitWithInputsAndContracts {
            run: super::RunId::new(9002),
            workflow,
            caps: test_fixtures::contract_capability_for(ActionId::new(0)),
            action_contracts: test_fixtures::contracts_through(ActionId::new(0)),
            inputs: Box::from([(SlotIdx::ZERO, SlotValue::I64(0))]),
        }),
        Ok(())
    );
    proptest::prop_assert_eq!(shard.tick(), Ok(true));
    proptest::prop_assert_eq!(shard.is_shutting_down(), false);
    Ok(())
}

#[test]
fn shard_tick_returns_false_when_shutting_down_and_queue_empty()
-> proptest::test_runner::TestCaseResult {
    let config = small_config();
    let mut shard = Shard::new(config)?;
    proptest::prop_assert_eq!(shard.enqueue(ShardCommand::Shutdown), Ok(()));
    proptest::prop_assert_eq!(shard.tick(), Ok(false));
    proptest::prop_assert_eq!(shard.tick(), Ok(false));
    proptest::prop_assert_eq!(shard.tick(), Ok(false));
    proptest::prop_assert_eq!(shard.is_shutting_down(), true);
    Ok(())
}

#[test]
fn shard_drain_for_shutdown_clears_queue_and_shuts_down() -> proptest::test_runner::TestCaseResult {
    let config = small_config();
    let mut shard = Shard::new(config)?;
    proptest::prop_assert_eq!(shard.enqueue(ShardCommand::Shutdown), Ok(()));
    proptest::prop_assert_eq!(shard.drain_for_shutdown(), Ok(()));
    proptest::prop_assert_eq!(shard.is_shutting_down(), true);
    proptest::prop_assert_eq!(shard.command_queue_len(), 0);
    Ok(())
}

#[test]
fn shard_drain_pending_and_shutdown_clears_timers_and_shuts_down()
-> proptest::test_runner::TestCaseResult {
    let config = small_config();
    let mut shard = Shard::new(config)?;
    proptest::prop_assert_eq!(shard.drain_pending_and_shutdown(), Ok(()));
    proptest::prop_assert_eq!(shard.is_shutting_down(), true);
    proptest::prop_assert_eq!(shard.pending_timer_count(), 0);
    proptest::prop_assert_eq!(shard.command_queue_len(), 0);
    Ok(())
}

#[test]
fn shard_remaining_capacity_decreases_after_each_enqueue() -> proptest::test_runner::TestCaseResult
{
    let config = ShardConfig {
        command_queue_capacity: 8,
        trace_capacity: 16,
        step_budget_per_tick: 4,
        max_active_runs: 4,
        max_open_gates: 1024,
        policy: vb_core::policy::RuntimePolicy::Relaxed,
    };
    let shard = Shard::new(config)?;
    let initial = shard.remaining_capacity();
    proptest::prop_assert_eq!(initial, 8);
    proptest::prop_assert_eq!(
        shard.enqueue(ShardCommand::Cancel {
            run: super::RunId::new(9999),
            reason: None,
        }),
        Ok(())
    );
    proptest::prop_assert_eq!(shard.remaining_capacity(), 7);
    proptest::prop_assert_eq!(shard.command_queue_len(), 1);
    Ok(())
}

#[test]
fn shard_can_process_commands_in_fifo_order() -> proptest::test_runner::TestCaseResult {
    let config = small_config();
    let mut shard = Shard::new(config)?;
    let Some(workflow) = suspended_workflow() else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let run_a = super::RunId::new(5001);
    let run_b = super::RunId::new(5002);
    proptest::prop_assert_eq!(
        shard.enqueue(ShardCommand::SubmitWithInputsAndContracts {
            run: run_a,
            workflow: workflow.clone(),
            caps: test_fixtures::contract_capability_for(ActionId::new(0)),
            action_contracts: test_fixtures::contracts_through(ActionId::new(0)),
            inputs: Box::from([(SlotIdx::ZERO, SlotValue::I64(0))]),
        }),
        Ok(())
    );
    proptest::prop_assert_eq!(
        shard.enqueue(ShardCommand::SubmitWithInputsAndContracts {
            run: run_b,
            workflow,
            caps: test_fixtures::contract_capability_for(ActionId::new(0)),
            action_contracts: test_fixtures::contracts_through(ActionId::new(0)),
            inputs: Box::from([(SlotIdx::ZERO, SlotValue::I64(0))]),
        }),
        Ok(())
    );
    proptest::prop_assert_eq!(shard.tick(), Ok(true));
    proptest::prop_assert_eq!(shard.active_run_count(), 1);
    proptest::prop_assert_eq!(shard.tick(), Ok(true));
    proptest::prop_assert_eq!(shard.active_run_count(), 2);
    Ok(())
}

#[test]
fn shard_command_queue_initial_capacity_matches_config() -> proptest::test_runner::TestCaseResult {
    let config = ShardConfig {
        command_queue_capacity: 256,
        trace_capacity: 16,
        step_budget_per_tick: 4,
        max_active_runs: 4,
        max_open_gates: 1024,
        policy: vb_core::policy::RuntimePolicy::Relaxed,
    };
    let shard = Shard::new(config)?;
    proptest::prop_assert_eq!(shard.command_queue_capacity(), 256);
    proptest::prop_assert_eq!(shard.remaining_capacity(), 256);
    proptest::prop_assert_eq!(shard.command_queue_len(), 0);
    proptest::prop_assert_eq!(shard.is_queue_full(), false);
    Ok(())
}

#[test]
fn shard_frame_pool_metrics_new_shard_has_no_pools() -> proptest::test_runner::TestCaseResult {
    let config = small_config();
    let shard = Shard::new(config)?;
    let (free, total) = shard.frame_pool_metrics();
    proptest::prop_assert_eq!(free, 0);
    proptest::prop_assert_eq!(total, 0);
    Ok(())
}

#[test]
fn shard_trace_ring_capacity_matches_config() -> proptest::test_runner::TestCaseResult {
    let config = ShardConfig {
        command_queue_capacity: 16,
        trace_capacity: 32,
        step_budget_per_tick: 4,
        max_active_runs: 4,
        max_open_gates: 1024,
        policy: vb_core::policy::RuntimePolicy::Relaxed,
    };
    let shard = Shard::new(config)?;
    let status = shard.status();
    proptest::prop_assert_eq!(status.trace_capacity, 32);
    Ok(())
}

#[test]
fn shard_pending_timer_count_zero_for_new_shard() -> proptest::test_runner::TestCaseResult {
    let config = small_config();
    let shard = Shard::new(config)?;
    proptest::prop_assert_eq!(shard.pending_timer_count(), 0);
    Ok(())
}

#[test]
fn shard_snapshot_run_returns_not_found_for_unknown_run() -> proptest::test_runner::TestCaseResult {
    let config = small_config();
    let shard = Shard::new(config)?;
    let unknown_run = super::RunId::new(8888);
    let response = shard.snapshot_run(unknown_run, 42);
    match response {
        InspectResponse::NotFound { run, correlation } => {
            proptest::prop_assert_eq!(run, unknown_run);
            proptest::prop_assert_eq!(correlation, 42);
        }
        InspectResponse::Found(_) => {
            return Err(proptest::test_runner::TestCaseError::fail(
                "expected NotFound for unknown run",
            ));
        }
    }
    Ok(())
}

#[test]
fn shard_snapshot_run_returns_found_for_active_run() -> proptest::test_runner::TestCaseResult {
    let config = small_config();
    let mut shard = Shard::new(config)?;
    let Some(workflow) = suspended_workflow() else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let run = super::RunId::new(6001);
    proptest::prop_assert_eq!(
        shard.enqueue(ShardCommand::SubmitWithInputsAndContracts {
            run,
            workflow,
            caps: test_fixtures::contract_capability_for(ActionId::new(0)),
            action_contracts: test_fixtures::contracts_through(ActionId::new(0)),
            inputs: Box::from([(SlotIdx::ZERO, SlotValue::I64(0))]),
        }),
        Ok(())
    );
    proptest::prop_assert_eq!(shard.tick(), Ok(true));
    let response = shard.snapshot_run(run, 99);
    match response {
        InspectResponse::Found(snapshot) => {
            proptest::prop_assert_eq!(snapshot.run, run);
            proptest::prop_assert_eq!(snapshot.correlation, 99);
        }
        InspectResponse::NotFound { .. } => {
            return Err(proptest::test_runner::TestCaseError::fail(
                "expected Found for active run",
            ));
        }
    }
    Ok(())
}

#[test]
fn shard_enqueue_rejects_when_queue_is_full() -> proptest::test_runner::TestCaseResult {
    let config = ShardConfig {
        command_queue_capacity: 2,
        trace_capacity: 16,
        step_budget_per_tick: 4,
        max_active_runs: 4,
        max_open_gates: 1024,
        policy: vb_core::policy::RuntimePolicy::Relaxed,
    };
    let shard = Shard::new(config)?;
    let cancel_cmd = ShardCommand::Cancel {
        run: super::RunId::new(7001),
        reason: None,
    };
    proptest::prop_assert_eq!(shard.enqueue(cancel_cmd.clone()), Ok(()));
    proptest::prop_assert_eq!(shard.enqueue(cancel_cmd.clone()), Ok(()));
    proptest::prop_assert_eq!(shard.enqueue(cancel_cmd), Err(RuntimeError::QueueFull));
    proptest::prop_assert_eq!(shard.is_queue_full(), true);
    Ok(())
}

#[test]
fn shard_is_queue_full_returns_false_when_below_capacity() -> proptest::test_runner::TestCaseResult
{
    let config = ShardConfig {
        command_queue_capacity: 4,
        trace_capacity: 16,
        step_budget_per_tick: 4,
        max_active_runs: 4,
        max_open_gates: 1024,
        policy: vb_core::policy::RuntimePolicy::Relaxed,
    };
    let shard = Shard::new(config)?;
    proptest::prop_assert_eq!(shard.is_queue_full(), false);
    let cancel_cmd = ShardCommand::Cancel {
        run: super::RunId::new(7002),
        reason: None,
    };
    proptest::prop_assert_eq!(shard.enqueue(cancel_cmd), Ok(()));
    proptest::prop_assert_eq!(shard.is_queue_full(), false);
    Ok(())
}

#[test]
fn shard_max_active_runs_rejects_excess_submissions() -> proptest::test_runner::TestCaseResult {
    let config = ShardConfig {
        command_queue_capacity: 16,
        trace_capacity: 16,
        step_budget_per_tick: 16,
        max_active_runs: 2,
        max_open_gates: 1024,
        policy: vb_core::policy::RuntimePolicy::Relaxed,
    };
    let mut shard = Shard::new(config)?;
    let Some(workflow) = suspended_workflow() else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let run_a = super::RunId::new(7003);
    let run_b = super::RunId::new(7004);
    let run_c = super::RunId::new(7005);
    proptest::prop_assert_eq!(
        shard.enqueue(ShardCommand::SubmitWithInputsAndContracts {
            run: run_a,
            workflow: workflow.clone(),
            caps: test_fixtures::contract_capability_for(ActionId::new(0)),
            action_contracts: test_fixtures::contracts_through(ActionId::new(0)),
            inputs: Box::from([(SlotIdx::ZERO, SlotValue::I64(0))]),
        }),
        Ok(())
    );
    proptest::prop_assert_eq!(shard.tick(), Ok(true));
    proptest::prop_assert_eq!(
        shard.enqueue(ShardCommand::SubmitWithInputsAndContracts {
            run: run_b,
            workflow: workflow.clone(),
            caps: test_fixtures::contract_capability_for(ActionId::new(0)),
            action_contracts: test_fixtures::contracts_through(ActionId::new(0)),
            inputs: Box::from([(SlotIdx::ZERO, SlotValue::I64(0))]),
        }),
        Ok(())
    );
    proptest::prop_assert_eq!(shard.tick(), Ok(true));
    proptest::prop_assert_eq!(shard.active_run_count(), 2);
    proptest::prop_assert_eq!(
        shard.enqueue(ShardCommand::SubmitWithInputsAndContracts {
            run: run_c,
            workflow,
            caps: test_fixtures::contract_capability_for(ActionId::new(0)),
            action_contracts: test_fixtures::contracts_through(ActionId::new(0)),
            inputs: Box::from([(SlotIdx::ZERO, SlotValue::I64(0))]),
        }),
        Ok(())
    );
    proptest::prop_assert_eq!(
        shard.tick(),
        Err(RuntimeError::ActiveRunCapacityExceeded { capacity: 2 })
    );
    proptest::prop_assert_eq!(shard.active_run_count(), 2);
    Ok(())
}

#[test]
fn shard_command_queue_capacity_match_is_exact_after_construction()
-> proptest::test_runner::TestCaseResult {
    let config = ShardConfig {
        command_queue_capacity: 512,
        trace_capacity: 16,
        step_budget_per_tick: 4,
        max_active_runs: 4,
        max_open_gates: 1024,
        policy: vb_core::policy::RuntimePolicy::Relaxed,
    };
    let shard = Shard::new(config)?;
    let status = shard.status();
    proptest::prop_assert_eq!(status.command_queue_capacity, 512);
    proptest::prop_assert_eq!(status.command_queue_depth, 0);
    proptest::prop_assert_eq!(shard.remaining_capacity(), 512);
    Ok(())
}

#[test]
fn shard_queue_is_empty_and_full_are_mutually_consistent() -> proptest::test_runner::TestCaseResult
{
    let config = ShardConfig {
        command_queue_capacity: 1,
        trace_capacity: 16,
        step_budget_per_tick: 4,
        max_active_runs: 4,
        max_open_gates: 1024,
        policy: vb_core::policy::RuntimePolicy::Relaxed,
    };
    let shard = Shard::new(config)?;
    proptest::prop_assert_eq!(shard.command_queue_len(), 0);
    proptest::prop_assert_eq!(shard.remaining_capacity(), 1);
    proptest::prop_assert_eq!(shard.is_queue_full(), false);
    let cancel_cmd = ShardCommand::Cancel {
        run: super::RunId::new(7006),
        reason: None,
    };
    proptest::prop_assert_eq!(shard.enqueue(cancel_cmd), Ok(()));
    proptest::prop_assert_eq!(shard.command_queue_len(), 1);
    proptest::prop_assert_eq!(shard.remaining_capacity(), 0);
    proptest::prop_assert_eq!(shard.is_queue_full(), true);
    Ok(())
}

#[test]
fn shard_multiple_runs_different_states_preserve_isolation() -> proptest::test_runner::TestCaseResult
{
    let config = small_config();
    let mut shard = Shard::new(config)?;
    let Some(workflow) = suspended_workflow() else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let run_a = super::RunId::new(8001);
    let run_b = super::RunId::new(8002);
    proptest::prop_assert_eq!(
        shard.enqueue(ShardCommand::SubmitWithInputsAndContracts {
            run: run_a,
            workflow: workflow.clone(),
            caps: test_fixtures::contract_capability_for(ActionId::new(0)),
            action_contracts: test_fixtures::contracts_through(ActionId::new(0)),
            inputs: Box::from([(SlotIdx::ZERO, SlotValue::I64(0))]),
        }),
        Ok(())
    );
    proptest::prop_assert_eq!(shard.tick(), Ok(true));
    proptest::prop_assert_eq!(
        insert_pending_timer_for_live_run(
            &mut shard,
            run_a,
            PendingTimer {
                step: vb_core::ids::StepIdx::ZERO,
                kind: PendingTimerKind::Wait,
                generation: 1,
                deadline: std::time::Instant::now(),
            },
        ),
        Ok(None)
    );
    proptest::prop_assert_eq!(
        shard.enqueue(ShardCommand::SubmitWithInputsAndContracts {
            run: run_b,
            workflow,
            caps: test_fixtures::contract_capability_for(ActionId::new(0)),
            action_contracts: test_fixtures::contracts_through(ActionId::new(0)),
            inputs: Box::from([(SlotIdx::ZERO, SlotValue::I64(0))]),
        }),
        Ok(())
    );
    proptest::prop_assert_eq!(shard.tick(), Ok(true));
    proptest::prop_assert_eq!(
        insert_pending_timer_for_live_run(
            &mut shard,
            run_b,
            PendingTimer {
                step: vb_core::ids::StepIdx::ZERO,
                kind: PendingTimerKind::Wait,
                generation: 1,
                deadline: std::time::Instant::now(),
            },
        ),
        Ok(None)
    );
    proptest::prop_assert_eq!(shard.active_run_count(), 2);
    let Some(_) = shard.timer_entry(run_a) else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "run_a should have a timer entry",
        ));
    };
    let Some(_) = shard.timer_entry(run_b) else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "run_b should have a timer entry",
        ));
    };
    proptest::prop_assert_eq!(
        shard.enqueue(ShardCommand::Cancel {
            run: run_a,
            reason: None,
        }),
        Ok(())
    );
    proptest::prop_assert_eq!(shard.tick(), Ok(true));
    proptest::prop_assert_eq!(shard.active_run_count(), 1);
    proptest::prop_assert_eq!(shard.timer_entry(run_b).is_some(), true);
    Ok(())
}

#[test]
fn shard_sequential_ticks_process_all_queued_commands() -> proptest::test_runner::TestCaseResult {
    let config = small_config();
    let mut shard = Shard::new(config)?;
    let Some(workflow_a) = suspended_workflow() else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let Some(workflow_b) = suspended_workflow() else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let run_a = super::RunId::new(8003);
    let run_b = super::RunId::new(8004);
    proptest::prop_assert_eq!(
        shard.enqueue(ShardCommand::SubmitWithInputsAndContracts {
            run: run_a,
            workflow: workflow_a,
            caps: test_fixtures::contract_capability_for(ActionId::new(0)),
            action_contracts: test_fixtures::contracts_through(ActionId::new(0)),
            inputs: Box::from([(SlotIdx::ZERO, SlotValue::I64(0))]),
        }),
        Ok(())
    );
    proptest::prop_assert_eq!(shard.tick(), Ok(true));
    proptest::prop_assert_eq!(
        shard.enqueue(ShardCommand::SubmitWithInputsAndContracts {
            run: run_b,
            workflow: workflow_b,
            caps: test_fixtures::contract_capability_for(ActionId::new(0)),
            action_contracts: test_fixtures::contracts_through(ActionId::new(0)),
            inputs: Box::from([(SlotIdx::ZERO, SlotValue::I64(0))]),
        }),
        Ok(())
    );
    proptest::prop_assert_eq!(shard.tick(), Ok(true));
    proptest::prop_assert_eq!(shard.active_run_count(), 2);
    proptest::prop_assert_eq!(shard.command_queue_len(), 0);
    Ok(())
}

#[test]
fn shard_cancel_command_removes_run_and_frees_resources() -> proptest::test_runner::TestCaseResult {
    let config = small_config();
    let mut shard = Shard::new(config)?;
    let Some(workflow) = suspended_workflow() else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let run = super::RunId::new(8005);
    proptest::prop_assert_eq!(
        shard.enqueue(ShardCommand::SubmitWithInputsAndContracts {
            run,
            workflow,
            caps: test_fixtures::contract_capability_for(ActionId::new(0)),
            action_contracts: test_fixtures::contracts_through(ActionId::new(0)),
            inputs: Box::from([(SlotIdx::ZERO, SlotValue::I64(0))]),
        }),
        Ok(())
    );
    proptest::prop_assert_eq!(shard.tick(), Ok(true));
    proptest::prop_assert_eq!(shard.active_run_count(), 1);
    proptest::prop_assert_eq!(
        shard.enqueue(ShardCommand::Cancel {
            run,
            reason: Some(String::from("test cancellation")),
        }),
        Ok(())
    );
    proptest::prop_assert_eq!(shard.tick(), Ok(true));
    proptest::prop_assert_eq!(shard.active_run_count(), 0);
    proptest::prop_assert_eq!(shard.pending_timer_count(), 0);
    Ok(())
}

#[test]
fn shard_remains_operational_after_tick_returns_error_for_bad_command()
-> proptest::test_runner::TestCaseResult {
    let config = small_config();
    let mut shard = Shard::new(config)?;
    let invalid_ticket = vb_core::action::ActionTicket {
        run: super::RunId::new(9999),
        step: vb_core::ids::StepIdx::ZERO,
        seq: vb_core::ids::SeqNo::ZERO,
        action: vb_core::ids::ActionId::new(0),
        run_attempt: 1,
        attempt: 1,
        idempotency_key: 0,
        capacity: 1,
        fencing_token: 0,
    };
    let output = vb_core::action::ActionOutputReady {
        output_slot: vb_core::ids::SlotIdx::ZERO,
        value: vb_core::value::SlotValue::I64(42),
        taint: vb_core::value::Taint::Clean,
        encoded_len: 0,
    };
    proptest::prop_assert_eq!(
        shard.enqueue(ShardCommand::ActionCompleted {
            ticket: invalid_ticket,
            output
        }),
        Ok(())
    );
    proptest::prop_assert_eq!(shard.tick(), Err(RuntimeError::RunNotFound));
    let Some(workflow) = suspended_workflow() else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let recovery_run = super::RunId::new(9006);
    proptest::prop_assert_eq!(
        shard.enqueue(ShardCommand::SubmitWithInputsAndContracts {
            run: recovery_run,
            workflow,
            caps: test_fixtures::contract_capability_for(ActionId::new(0)),
            action_contracts: test_fixtures::contracts_through(ActionId::new(0)),
            inputs: Box::from([(SlotIdx::ZERO, SlotValue::I64(0))]),
        }),
        Ok(())
    );
    proptest::prop_assert_eq!(shard.tick(), Ok(true));
    proptest::prop_assert_eq!(shard.active_run_count(), 1);
    Ok(())
}

#[test]
fn shard_after_cancel_run_can_accept_new_run_with_same_id() -> proptest::test_runner::TestCaseResult
{
    let config = small_config();
    let mut shard = Shard::new(config)?;
    let Some(workflow) = suspended_workflow() else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let run = super::RunId::new(9007);
    proptest::prop_assert_eq!(
        shard.enqueue(ShardCommand::SubmitWithInputsAndContracts {
            run,
            workflow: workflow.clone(),
            caps: test_fixtures::contract_capability_for(ActionId::new(0)),
            action_contracts: test_fixtures::contracts_through(ActionId::new(0)),
            inputs: Box::from([(SlotIdx::ZERO, SlotValue::I64(0))]),
        }),
        Ok(())
    );
    proptest::prop_assert_eq!(shard.tick(), Ok(true));
    proptest::prop_assert_eq!(
        shard.enqueue(ShardCommand::Cancel { run, reason: None }),
        Ok(())
    );
    proptest::prop_assert_eq!(shard.tick(), Ok(true));
    proptest::prop_assert_eq!(shard.active_run_count(), 0);
    proptest::prop_assert_eq!(
        shard.enqueue(ShardCommand::SubmitWithInputsAndContracts {
            run,
            workflow,
            caps: test_fixtures::contract_capability_for(ActionId::new(0)),
            action_contracts: test_fixtures::contracts_through(ActionId::new(0)),
            inputs: Box::from([(SlotIdx::ZERO, SlotValue::I64(0))]),
        }),
        Ok(())
    );
    proptest::prop_assert_eq!(shard.tick(), Ok(true));
    proptest::prop_assert_eq!(shard.active_run_count(), 1);
    Ok(())
}

#[test]
fn shard_enqueue_rejects_submit_after_shutdown() -> proptest::test_runner::TestCaseResult {
    let config = small_config();
    let mut shard = Shard::new(config)?;
    proptest::prop_assert_eq!(shard.enqueue(ShardCommand::Shutdown), Ok(()));
    proptest::prop_assert_eq!(shard.tick(), Ok(false));
    let Some(workflow) = suspended_workflow() else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    proptest::prop_assert_eq!(
        shard.enqueue(ShardCommand::Submit {
            run: super::RunId::new(9008),
            workflow,
            caps: vb_core::capability::CapabilitySet::empty(),
        }),
        Err(RuntimeError::ShutdownInProgress)
    );
    proptest::prop_assert_eq!(shard.tick(), Ok(false));
    proptest::prop_assert_eq!(shard.counters().snapshot().runs_submitted, 0);
    proptest::prop_assert_eq!(shard.active_run_count(), 0);
    Ok(())
}

#[test]
fn shard_submit_rejects_duplicate_run_id_with_exact_error() -> proptest::test_runner::TestCaseResult
{
    let config = small_config();
    let mut shard = Shard::new(config)?;
    let Some(workflow) = suspended_workflow() else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let run = super::RunId::new(9009);
    proptest::prop_assert_eq!(
        shard.enqueue(ShardCommand::SubmitWithInputsAndContracts {
            run,
            workflow: workflow.clone(),
            caps: test_fixtures::contract_capability_for(ActionId::new(0)),
            action_contracts: test_fixtures::contracts_through(ActionId::new(0)),
            inputs: Box::from([(SlotIdx::ZERO, SlotValue::I64(0))]),
        }),
        Ok(())
    );
    proptest::prop_assert_eq!(shard.tick(), Ok(true));
    proptest::prop_assert_eq!(
        shard.enqueue(ShardCommand::SubmitWithInputsAndContracts {
            run,
            workflow,
            caps: test_fixtures::contract_capability_for(ActionId::new(0)),
            action_contracts: test_fixtures::contracts_through(ActionId::new(0)),
            inputs: Box::from([(SlotIdx::ZERO, SlotValue::I64(0))]),
        }),
        Ok(())
    );
    proptest::prop_assert_eq!(shard.tick(), Err(RuntimeError::RunAlreadyExists));
    proptest::prop_assert_eq!(shard.active_run_count(), 1);
    Ok(())
}

#[test]
fn shard_timer_entry_returns_none_for_unknown_run() -> proptest::test_runner::TestCaseResult {
    let config = small_config();
    let shard = Shard::new(config)?;
    let entry = shard.timer_entry(super::RunId::new(9010));
    proptest::prop_assert_eq!(entry, None);
    Ok(())
}

#[cfg(kani)]
mod kani_proofs {
    use super::super::*;

    #[kani::proof]
    fn verify_command_queue_capacity_never_exceeded() {
        let capacity: usize = kani::any();
        kani::assume(capacity > 0);
        kani::assume(capacity <= super::MAX_COMMAND_QUEUE_CAPACITY);
        let config = ShardConfig {
            command_queue_capacity: capacity,
            trace_capacity: 16,
            step_budget_per_tick: 4,
            max_active_runs: 4,
            max_open_gates: 1024,
            policy: vb_core::policy::RuntimePolicy::Relaxed,
        };
        let shard = Shard::new(config).expect("valid test configuration");
        assert_eq!(shard.command_queue_capacity(), capacity);
        assert_eq!(shard.command_queue_len(), 0);
        assert!(shard.remaining_capacity() <= capacity);
        assert_eq!(shard.remaining_capacity(), capacity);
    }

    #[kani::proof]
    fn verify_queue_remaining_capacity_never_overflows() {
        let capacity: usize = kani::any();
        kani::assume(capacity > 0);
        kani::assume(capacity <= super::MAX_COMMAND_QUEUE_CAPACITY);
        let shard = Shard::new(ShardConfig {
            command_queue_capacity: capacity,
            trace_capacity: 16,
            step_budget_per_tick: 4,
            max_active_runs: 4,
            max_open_gates: 1024,
            policy: vb_core::policy::RuntimePolicy::Relaxed,
        })
        .expect("valid test configuration");
        let rem = shard.remaining_capacity();
        assert!(rem <= capacity);
    }

    #[kani::proof]
    fn verify_is_queue_full_consistent_with_length() {
        let capacity: usize = kani::any();
        kani::assume(capacity > 0);
        kani::assume(capacity <= super::MAX_COMMAND_QUEUE_CAPACITY);
        let shard = Shard::new(ShardConfig {
            command_queue_capacity: capacity,
            trace_capacity: 16,
            step_budget_per_tick: 4,
            max_active_runs: 4,
            max_open_gates: 1024,
            policy: vb_core::policy::RuntimePolicy::Relaxed,
        })
        .expect("valid test configuration");
        let len = shard.command_queue_len();
        let is_full = shard.is_queue_full();
        assert_eq!(is_full, len == capacity);
    }

    #[kani::proof]
    fn verify_runtime_state_transitions_produce_valid_states() {
        let state: u8 = kani::any();
        kani::assume(state < 5);
        let runtime_state = match state {
            0 => super::super::RuntimeState::Initial,
            1 => super::super::RuntimeState::Running,
            2 => super::super::RuntimeState::Resumable,
            3 => super::super::RuntimeState::Resuming,
            4 => super::super::RuntimeState::Failed,
            _ => unreachable!(),
        };
        match runtime_state {
            super::super::RuntimeState::Initial => {
                assert!(!runtime_state.is_resumable());
            }
            super::super::RuntimeState::Running => {
                assert!(!runtime_state.is_resumable());
            }
            super::super::RuntimeState::Resumable => {
                assert!(runtime_state.is_resumable());
            }
            super::super::RuntimeState::Resuming => {
                assert!(!runtime_state.is_resumable());
            }
            super::super::RuntimeState::Failed => {
                assert!(!runtime_state.is_resumable());
            }
        }
    }

    #[kani::proof]
    fn verify_runtime_event_terminal_state_produces_correct_classification() {
        let event_idx: u8 = kani::any();
        kani::assume(event_idx < 10);
        let event = match event_idx {
            0 => super::super::RuntimeEvent::Submit,
            1 => super::super::RuntimeEvent::Resume,
            2 => super::super::RuntimeEvent::ResumeRollback,
            3 => super::super::RuntimeEvent::DriveContinue,
            4 => super::super::RuntimeEvent::DriveFinished,
            5 => super::super::RuntimeEvent::AwaitAction,
            6 => super::super::RuntimeEvent::AwaitTimer,
            7 => super::super::RuntimeEvent::Fail,
            8 => super::super::RuntimeEvent::TerminalRemove,
            _ => super::super::RuntimeEvent::Submit,
        };
        let terminal = event.is_terminal();
        let resumable = event.is_resumable();
        assert!(
            terminal != resumable || (!terminal && !resumable),
            "event cannot be both terminal and resumable: {event:?}"
        );
        if terminal {
            assert!(matches!(
                event,
                super::super::RuntimeEvent::Fail
                    | super::super::RuntimeEvent::TerminalRemove
                    | super::super::RuntimeEvent::DriveFinished
            ));
        }
    }

    #[kani::proof]
    fn verify_is_valid_command_queue_capacity_within_domain() {
        let cap: usize = kani::any();
        let valid = crate::shard::types::is_valid_command_queue_capacity(cap);
        if cap == 0 {
            assert!(!valid);
        } else if cap > super::MAX_COMMAND_QUEUE_CAPACITY {
            assert!(!valid);
        } else {
            assert!(valid);
        }
    }

    #[kani::proof]
    fn verify_shard_config_new_zero_capacity_always_rejected() {
        let policy: u8 = kani::any();
        kani::assume(policy < 5);
        let pol = match policy {
            0 => vb_core::policy::RuntimePolicy::Strict,
            1 => vb_core::policy::RuntimePolicy::Relaxed,
            2 => vb_core::policy::RuntimePolicy::Journaled,
            _ => vb_core::policy::RuntimePolicy::Strict,
        };
        let result = ShardConfig::new(0, 4096, 1000, 1, 1, pol);
        assert!(matches!(
            result,
            Err(crate::error::RuntimeError::CommandQueueCapacityExceeded { .. })
        ));
    }

    #[kani::proof]
    fn verify_pending_timer_matches_authority_with_matching_fields() {
        let generation: u64 = kani::any();
        let deadline_ms: u64 = kani::any();
        kani::assume(deadline_ms < u64::MAX / 2);
        let kind: u8 = kani::any();
        kani::assume(kind < 2);
        let kind = match kind {
            0 => super::PendingTimerKind::Wait,
            _ => super::PendingTimerKind::Ask,
        };
        let kani_deadline = std::time::Instant::now();
        let timer = super::PendingTimer {
            step: vb_core::ids::StepIdx::new(0),
            kind,
            generation,
            deadline: kani_deadline,
        };
        assert!(timer.matches_authority(generation, kani_deadline, kind));
        if generation > 0 {
            assert!(!timer.matches_authority(generation.wrapping_sub(1), kani_deadline, kind));
        }
    }
}
