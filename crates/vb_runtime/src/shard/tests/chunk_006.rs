#[test]
fn shard_inspect_captures_executed_count() -> proptest::test_runner::TestCaseResult {
    let config = small_config();
    let mut shard = Shard::new(config)?;
    let Some(workflow) = finished_workflow() else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let run = super::RunId::new(81);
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
    proptest::prop_assert_eq!(shard.counters().snapshot().steps_executed, 2);
    Ok(())
}

#[test]
fn shard_tick_processes_commands_in_fifo_order() -> proptest::test_runner::TestCaseResult {
    let config = small_config();
    let mut shard = Shard::new(config)?;
    let Some(wf1) = finished_workflow() else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let Some(wf2) = suspended_workflow() else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    proptest::prop_assert_eq!(
        shard.enqueue(ShardCommand::SubmitWithContracts {
            run: super::RunId::new(100),
            workflow: wf1,
            caps: test_fixtures::contract_capability_for(ActionId::new(0)),
            action_contracts: test_fixtures::contracts_through(ActionId::new(0)),
        }),
        Ok(())
    );
    proptest::prop_assert_eq!(
        shard.enqueue(ShardCommand::SubmitWithInputsAndContracts {
            inputs: Box::from([(vb_core::SlotIdx::ZERO, vb_core::SlotValue::I64(0))]),
            run: super::RunId::new(101),
            workflow: wf2,
            caps: test_fixtures::contract_capability_for(ActionId::new(0)),
            action_contracts: test_fixtures::contracts_through(ActionId::new(0)),
        }),
        Ok(())
    );
    proptest::prop_assert_eq!(shard.tick(), Ok(true));
    proptest::prop_assert_eq!(shard.tick(), Ok(true));
    proptest::prop_assert_eq!(shard.counters().snapshot().runs_submitted, 2);
    proptest::prop_assert_eq!(shard.counters().snapshot().runs_completed, 1);
    Ok(())
}

#[test]
fn shard_resume_continues_suspended_run() -> proptest::test_runner::TestCaseResult {
    let config = small_config();
    let mut shard = Shard::new(config)?;
    let Some(workflow) = suspended_workflow() else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let run = super::RunId::new(90);
    proptest::prop_assert_eq!(
        shard.enqueue(ShardCommand::SubmitWithInputsAndContracts {
            run,
            workflow,
            caps: test_fixtures::contract_capability_for(ActionId::new(0)),
            action_contracts: test_fixtures::contracts_through(ActionId::new(0)),
            inputs: Box::from([(SlotIdx::ZERO, SlotValue::I64(0))])
        }),
        Ok(())
    );
    proptest::prop_assert_eq!(shard.tick(), Ok(true));
    proptest::prop_assert_eq!(shard.enqueue(ShardCommand::Resume { run }), Ok(()));
    proptest::prop_assert_eq!(shard.tick(), Ok(true));
    Ok(())
}

#[test]
fn shard_take_inspect_response_returns_none_initially() -> proptest::test_runner::TestCaseResult {
    let config = small_config();
    let mut shard = Shard::new(config)?;
    let response = shard.take_inspect_response();
    proptest::prop_assert_eq!(response, None);
    Ok(())
}

#[test]
fn shard_take_inspect_response_clears_after_take() -> proptest::test_runner::TestCaseResult {
    let config = small_config();
    let mut shard = Shard::new(config)?;
    let Some(workflow) = suspended_workflow() else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let run = super::RunId::new(95);
    proptest::prop_assert_eq!(
        shard.enqueue(ShardCommand::SubmitWithInputsAndContracts {
            inputs: Box::from([(vb_core::SlotIdx::ZERO, vb_core::SlotValue::I64(0))]),
            run,
            workflow,
            caps: test_fixtures::contract_capability_for(ActionId::new(0)),
            action_contracts: test_fixtures::contracts_through(ActionId::new(0)),
        }),
        Ok(())
    );
    proptest::prop_assert_eq!(shard.tick(), Ok(true));
    proptest::prop_assert_eq!(
        shard.enqueue(ShardCommand::Inspect {
            run,
            correlation: 1,
        }),
        Ok(())
    );
    proptest::prop_assert_eq!(shard.tick(), Ok(true));
    let first = shard.take_inspect_response();
    proptest::prop_assert_eq!(first.is_some(), true);
    let second = shard.take_inspect_response();
    proptest::prop_assert_eq!(second, None);
    Ok(())
}

#[test]
fn shard_is_shutting_down_defaults_to_false() -> proptest::test_runner::TestCaseResult {
    let config = small_config();
    let shard = Shard::new(config)?;
    proptest::prop_assert_eq!(shard.is_shutting_down(), false);
    Ok(())
}

#[test]
fn shard_config_default_values() {
    let config = ShardConfig::default();
    assert_eq!(config.command_queue_capacity, 1024);
    assert_eq!(config.trace_capacity, 4096);
    assert_eq!(config.step_budget_per_tick, 1000);
    assert_eq!(config.max_active_runs, 1024);
}

#[test]
fn shard_config_equality_same_values() {
    let a = ShardConfig::default();
    let b = ShardConfig::default();
    assert_eq!(a, b);
}

#[test]
fn shard_config_equality_differs() {
    let a = ShardConfig::default();
    let b = ShardConfig {
        command_queue_capacity: 1,
        trace_capacity: 1,
        step_budget_per_tick: 1,
        max_active_runs: 1,
        max_open_gates: 1024,
        policy: vb_core::policy::RuntimePolicy::Relaxed,
    };
    assert_ne!(a, b);
}

#[test]
fn shard_config_clone_preserves_values() {
    let original = small_config();
    let cloned = original.clone();
    assert_eq!(cloned, original);
}

#[test]
fn shard_command_equality_submit() -> Result<(), String> {
    let Some(wf) = suspended_workflow() else {
        return Err("the test could not be set up".to_owned());
    };
    let a = ShardCommand::Submit {
        run: super::RunId::new(1),
        workflow: wf.clone(),
        caps: test_fixtures::contract_capability_for(ActionId::new(0)),
    };
    let b = ShardCommand::Submit {
        run: super::RunId::new(1),
        workflow: wf,
        caps: test_fixtures::contract_capability_for(ActionId::new(0)),
    };
    check_assert_eq!(a, b);
    Ok(())
}

#[test]
fn shard_command_equality_cancel() {
    let a = ShardCommand::Cancel {
        run: super::RunId::new(1),
        reason: None,
    };
    let b = ShardCommand::Cancel {
        run: super::RunId::new(1),
        reason: None,
    };
    assert_eq!(a, b);
}

#[test]
fn shard_command_equality_differs_run_id() {
    let a = ShardCommand::Cancel {
        run: super::RunId::new(1),
        reason: None,
    };
    let b = ShardCommand::Cancel {
        run: super::RunId::new(2),
        reason: None,
    };
    assert_ne!(a, b);
}

#[test]
fn shard_command_equality_shutdown() {
    let a = ShardCommand::Shutdown;
    let b = ShardCommand::Shutdown;
    assert_eq!(a, b);
}

#[test]
fn shard_command_equality_inspect() {
    let a = ShardCommand::Inspect {
        run: super::RunId::new(1),
        correlation: 42,
    };
    let b = ShardCommand::Inspect {
        run: super::RunId::new(1),
        correlation: 42,
    };
    assert_eq!(a, b);
}

#[test]
fn shard_command_equality_inspect_differs_correlation() {
    let a = ShardCommand::Inspect {
        run: super::RunId::new(1),
        correlation: 1,
    };
    let b = ShardCommand::Inspect {
        run: super::RunId::new(1),
        correlation: 2,
    };
    assert_ne!(a, b);
}

#[test]
fn shard_command_equality_action_completed() {
    let a = ShardCommand::ActionCompletedLegacy {
        run: super::RunId::new(1),
        step: vb_core::ids::StepIdx::new(0),
    };
    let b = ShardCommand::ActionCompletedLegacy {
        run: super::RunId::new(1),
        step: vb_core::ids::StepIdx::new(0),
    };
    assert_eq!(a, b);
}
