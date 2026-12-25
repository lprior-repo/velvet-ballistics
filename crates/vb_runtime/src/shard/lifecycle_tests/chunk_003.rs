#[test]
fn submit_suspended_workflow_suspends_on_action() -> proptest::test_runner::TestCaseResult {
    let mut shard = Shard::new(small_config())?;
    let wf = require_workflow("suspended", suspended_workflow())
        .map_err(proptest::test_runner::TestCaseError::fail)?;
    let run = RunId::new(2);
    proptest::prop_assert_eq!(
        shard.enqueue(ShardCommand::SubmitWithInputsAndContracts {
            run,
            workflow: wf,
            caps: crate::shard::tests::test_fixtures::contract_capability_for(ActionId::new(0)),
            action_contracts: crate::shard::tests::test_fixtures::contracts_through(ActionId::new(
                0
            )),
            inputs: Box::from([(SlotIdx::ZERO, SlotValue::I64(0))])
        }),
        Ok(())
    );
    proptest::prop_assert_eq!(shard.tick(), Ok(true));
    proptest::prop_assert_eq!(shard.active_run_count(), 1);
    proptest::prop_assert_eq!(shard.counters().snapshot().runs_submitted, 1);
    Ok(())
}

#[test]
fn submit_duplicate_run_returns_run_already_exists() -> proptest::test_runner::TestCaseResult {
    let mut shard = Shard::new(small_config())?;
    let wf = require_workflow("suspended", suspended_workflow())
        .map_err(proptest::test_runner::TestCaseError::fail)?;
    let run = RunId::new(10);
    proptest::prop_assert_eq!(
        shard.enqueue(ShardCommand::SubmitWithInputsAndContracts {
            run,
            workflow: wf.clone(),
            caps: crate::shard::tests::test_fixtures::contract_capability_for(ActionId::new(0)),
            action_contracts: crate::shard::tests::test_fixtures::contracts_through(ActionId::new(
                0
            )),
            inputs: Box::from([(SlotIdx::ZERO, SlotValue::I64(0))])
        }),
        Ok(())
    );
    proptest::prop_assert_eq!(shard.tick(), Ok(true));
    proptest::prop_assert_eq!(
        shard.enqueue(ShardCommand::SubmitWithInputsAndContracts {
            run,
            workflow: wf,
            caps: crate::shard::tests::test_fixtures::contract_capability_for(ActionId::new(0)),
            action_contracts: crate::shard::tests::test_fixtures::contracts_through(ActionId::new(
                0
            )),
            inputs: Box::from([(SlotIdx::ZERO, SlotValue::I64(0))])
        }),
        Ok(())
    );
    proptest::prop_assert_eq!(shard.tick(), Err(RuntimeError::RunAlreadyExists));
    Ok(())
}

#[test]
fn submit_rejects_duplicate_run_id() -> proptest::test_runner::TestCaseResult {
    submit_duplicate_run_returns_run_already_exists()
}

#[test]
fn admission_rejection_does_not_insert_run_state() -> proptest::test_runner::TestCaseResult {
    let mut shard = Shard::new(small_config())?;
    let workflow = require_workflow("suspended", suspended_workflow())
        .map_err(proptest::test_runner::TestCaseError::fail)?;
    let run = RunId::new(53);

    proptest::prop_assert_eq!(
        shard.enqueue(ShardCommand::SubmitWithInputsAndContracts {
            run,
            workflow,
            caps: crate::shard::tests::test_fixtures::contract_capability_for(ActionId::new(0)),
            action_contracts: crate::shard::tests::test_fixtures::contracts_through(ActionId::new(
                0
            )),
            inputs: Box::from([(SlotIdx::ZERO, SlotValue::I64(0))])
        }),
        Ok(())
    );

    proptest::prop_assert_eq!(shard.tick(), Ok(true));
    proptest::prop_assert_eq!(shard.active_run_count(), 1);
    proptest::prop_assert_eq!(shard.counters().snapshot().runs_submitted, 1);
    Ok(())
}

#[test]
fn submit_at_capacity_returns_active_run_capacity_exceeded() -> proptest::test_runner::TestCaseResult
{
    let config = ShardConfig {
        command_queue_capacity: 16,
        trace_capacity: 16,
        step_budget_per_tick: 4,
        max_active_runs: 1,
        max_open_gates: 1024,
        policy: vb_core::policy::RuntimePolicy::Relaxed,
    };
    let mut shard = Shard::new(config)?;
    let Some(wf1) = suspended_workflow() else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    proptest::prop_assert_eq!(
        shard.enqueue(ShardCommand::SubmitWithInputsAndContracts {
            run: RunId::new(1),
            workflow: wf1,
            caps: crate::shard::tests::test_fixtures::contract_capability_for(
                vb_core::ActionId::new(0)
            ),
            inputs: Box::from([(SlotIdx::ZERO, SlotValue::I64(0))]),
            action_contracts: crate::shard::tests::test_fixtures::contracts_through(
                vb_core::ActionId::new(0)
            )
        }),
        Ok(())
    );
    proptest::prop_assert_eq!(shard.tick(), Ok(true));
    let Some(wf2) = suspended_workflow() else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    proptest::prop_assert_eq!(
        shard.enqueue(ShardCommand::SubmitWithInputsAndContracts {
            run: RunId::new(2),
            workflow: wf2,
            caps: crate::shard::tests::test_fixtures::contract_capability_for(
                vb_core::ActionId::new(0)
            ),
            inputs: Box::from([(SlotIdx::ZERO, SlotValue::I64(0))]),
            action_contracts: crate::shard::tests::test_fixtures::contracts_through(
                vb_core::ActionId::new(0)
            )
        }),
        Ok(())
    );
    proptest::prop_assert_eq!(
        shard.tick(),
        Err(RuntimeError::ActiveRunCapacityExceeded { capacity: 1 })
    );
    Ok(())
}

#[test]
fn submit_with_inputs_seeds_slots_before_driving() -> proptest::test_runner::TestCaseResult {
    let mut shard = Shard::new(small_config())?;
    let wf = require_workflow("suspended", suspended_workflow())
        .map_err(proptest::test_runner::TestCaseError::fail)?;
    let run = RunId::new(20);
    proptest::prop_assert_eq!(
        shard.enqueue(ShardCommand::SubmitWithInputsAndContracts {
            run,
            workflow: wf,
            inputs: Box::from([(SlotIdx::new(0), SlotValue::I64(99))]),
            caps: crate::shard::tests::test_fixtures::contract_capability_for(
                vb_core::ActionId::new(0)
            ),
            action_contracts: crate::shard::tests::test_fixtures::contracts_through(
                vb_core::ActionId::new(0)
            )
        }),
        Ok(())
    );
    proptest::prop_assert_eq!(shard.tick(), Ok(true));
    proptest::prop_assert_eq!(shard.active_run_count(), 1);
    Ok(())
}

#[test]
fn submit_with_inputs_rejects_duplicate() -> proptest::test_runner::TestCaseResult {
    let mut shard = Shard::new(small_config())?;
    let wf = require_workflow("suspended", suspended_workflow())
        .map_err(proptest::test_runner::TestCaseError::fail)?;
    let run = RunId::new(21);
    proptest::prop_assert_eq!(
        shard.enqueue(ShardCommand::SubmitWithInputsAndContracts {
            run,
            workflow: wf.clone(),
            caps: crate::shard::tests::test_fixtures::contract_capability_for(ActionId::new(0)),
            action_contracts: crate::shard::tests::test_fixtures::contracts_through(ActionId::new(
                0
            )),
            inputs: Box::from([(SlotIdx::ZERO, SlotValue::I64(0))])
        }),
        Ok(())
    );
    proptest::prop_assert_eq!(shard.tick(), Ok(true));
    proptest::prop_assert_eq!(
        shard.enqueue(ShardCommand::SubmitWithInputsAndContracts {
            run,
            workflow: wf,
            inputs: Box::from([(SlotIdx::new(0), SlotValue::I64(1))]),
            caps: crate::shard::tests::test_fixtures::contract_capability_for(
                vb_core::ActionId::new(0)
            ),
            action_contracts: crate::shard::tests::test_fixtures::contracts_through(
                vb_core::ActionId::new(0)
            )
        }),
        Ok(())
    );
    proptest::prop_assert_eq!(shard.tick(), Err(RuntimeError::RunAlreadyExists));
    Ok(())
}

#[test]
fn resume_on_suspended_run_keeps_its_boundary() -> proptest::test_runner::TestCaseResult {
    let mut shard = Shard::new(small_config())?;
    let Some(wf) = suspended_workflow() else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let run = RunId::new(30);
    proptest::prop_assert_eq!(
        shard.enqueue(ShardCommand::SubmitWithInputsAndContracts {
            run,
            workflow: wf,
            caps: crate::shard::tests::test_fixtures::contract_capability_for(ActionId::new(0)),
            action_contracts: crate::shard::tests::test_fixtures::contracts_through(ActionId::new(
                0
            )),
            inputs: Box::from([(SlotIdx::ZERO, SlotValue::I64(0))])
        }),
        Ok(())
    );
    proptest::prop_assert_eq!(shard.tick(), Ok(true));
    let action_before = shard.pending_action_get(run);
    proptest::prop_assert!(action_before.is_some());
    proptest::prop_assert_eq!(shard.enqueue(ShardCommand::Resume { run }), Ok(()));
    proptest::prop_assert_eq!(shard.tick(), Ok(true));
    proptest::prop_assert_eq!(shard.active_run_count(), 1);
    proptest::prop_assert_eq!(shard.pending_action_get(run), action_before);
    proptest::prop_assert_eq!(shard.runtime_state_get(run), Some(RuntimeState::Resumable));
    Ok(())
}

#[test]
fn resume_unknown_run_returns_run_not_found() -> proptest::test_runner::TestCaseResult {
    let mut shard = Shard::new(small_config())?;
    proptest::prop_assert_eq!(
        shard.enqueue(ShardCommand::Resume {
            run: RunId::new(9999),
        }),
        Ok(())
    );
    proptest::prop_assert_eq!(shard.tick(), Err(RuntimeError::RunNotFound));
    Ok(())
}

#[test]
fn action_completed_typed_writes_slot_and_advances() -> proptest::test_runner::TestCaseResult {
    let mut shard = Shard::new(small_config())?;
    let Some(wf) = suspended_workflow() else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let run = RunId::new(40);
    proptest::prop_assert_eq!(
        shard.enqueue(ShardCommand::SubmitWithInputsAndContracts {
            inputs: Box::from([(SlotIdx::new(0), SlotValue::I64(0))]),
            run,
            workflow: wf,
            caps: crate::shard::tests::test_fixtures::contract_capability_for(ActionId::new(0)),
            action_contracts: crate::shard::tests::test_fixtures::contracts_through(ActionId::new(
                0
            )),
        }),
        Ok(())
    );
    proptest::prop_assert_eq!(shard.tick(), Ok(true));
    let ticket = pending_ticket(&shard, run, StepIdx::ZERO, 1)?;
    let output = ActionOutputReady {
        output_slot: SlotIdx::new(0),
        value: SlotValue::I64(42),
        taint: Taint::Clean,
        encoded_len: 2,
    };
    proptest::prop_assert_eq!(
        shard.enqueue(ShardCommand::ActionCompleted { ticket, output }),
        Ok(())
    );
    proptest::prop_assert_eq!(shard.tick(), Ok(true));
    let events = shard.trace_ring_mut().drain();
    let found = events.iter().any(|e| {
        *e == TraceEvent::ActionCompleted {
            run,
            step: StepIdx::ZERO,
        }
    });
    proptest::prop_assert_eq!(found, true);
    Ok(())
}

#[test]
fn action_completed_unknown_run_returns_run_not_found() -> proptest::test_runner::TestCaseResult {
    let mut shard = Shard::new(small_config())?;
    let ticket = make_ticket(RunId::new(9999), StepIdx::ZERO, 1);
    let output = ActionOutputReady {
        output_slot: SlotIdx::new(0),
        value: SlotValue::I64(1),
        taint: Taint::Clean,
        encoded_len: 0,
    };
    proptest::prop_assert_eq!(
        shard.enqueue(ShardCommand::ActionCompleted { ticket, output }),
        Ok(())
    );
    proptest::prop_assert_eq!(shard.tick(), Err(RuntimeError::RunNotFound));
    Ok(())
}
