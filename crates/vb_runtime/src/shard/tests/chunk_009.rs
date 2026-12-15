#[test]
fn shard_cancel_then_resubmit_then_cancel_increments_failed_twice()
-> proptest::test_runner::TestCaseResult {
    let config = small_config();
    let mut shard = Shard::new(config)?;
    let Some(workflow) = suspended_workflow() else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let run = super::RunId::new(301);
    proptest::prop_assert_eq!(
        shard.enqueue(ShardCommand::SubmitWithInputs {
            inputs: Box::from([(vb_core::SlotIdx::ZERO, vb_core::SlotValue::I64(0))]),
            run,
            workflow: workflow.clone(),
            caps: vb_core::capability::CapabilitySet::empty()
        }),
        Ok(())
    );
    proptest::prop_assert_eq!(shard.tick(), Ok(true));
    proptest::prop_assert_eq!(
        shard.enqueue(ShardCommand::Cancel { run, reason: None }),
        Ok(())
    );
    proptest::prop_assert_eq!(shard.tick(), Ok(true));
    proptest::prop_assert_eq!(
        shard.enqueue(ShardCommand::SubmitWithInputs {
            inputs: Box::from([(vb_core::SlotIdx::ZERO, vb_core::SlotValue::I64(0))]),
            run,
            workflow: workflow.clone(),
            caps: vb_core::capability::CapabilitySet::empty()
        }),
        Ok(())
    );
    proptest::prop_assert_eq!(shard.tick(), Ok(true));
    proptest::prop_assert_eq!(
        shard.enqueue(ShardCommand::Cancel { run, reason: None }),
        Ok(())
    );
    proptest::prop_assert_eq!(shard.tick(), Ok(true));
    proptest::prop_assert_eq!(shard.counters().snapshot().runs_failed, 2);
    proptest::prop_assert_eq!(shard.counters().snapshot().runs_submitted, 2);
    Ok(())
}

#[test]
fn shard_action_completed_with_wrong_action_id_returns_invalid_completion()
-> proptest::test_runner::TestCaseResult {
    let config = small_config();
    let mut shard = Shard::new(config)?;
    let Some(workflow) = suspended_workflow() else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let run = super::RunId::new(302);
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
    let ticket = vb_core::action::ActionTicket {
        run,
        step: vb_core::ids::StepIdx::ZERO,
        seq: vb_core::ids::SeqNo::ZERO,
        action: ActionId::new(99),
        run_attempt: 1,
        attempt: 1,
        idempotency_key: 0,
        capacity: 1,
        fencing_token: 0,
    };
    let output = vb_core::action::ActionOutputReady {
        output_slot: SlotIdx::new(0),
        value: vb_core::value::SlotValue::I64(1),
        taint: vb_core::value::Taint::Clean,
        encoded_len: 8,
    };
    proptest::prop_assert_eq!(
        shard.enqueue(ShardCommand::ActionCompleted { ticket, output }),
        Ok(())
    );
    proptest::prop_assert_eq!(shard.tick(), Err(RuntimeError::InvalidActionCompletion));
    Ok(())
}

#[test]
fn shard_action_completed_for_finished_run_returns_run_not_found()
-> proptest::test_runner::TestCaseResult {
    let config = small_config();
    let mut shard = Shard::new(config)?;
    let Some(workflow) = finished_workflow() else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let run = super::RunId::new(303);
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
fn shard_snapshot_run_after_cancel_returns_not_found() -> proptest::test_runner::TestCaseResult {
    let config = small_config();
    let mut shard = Shard::new(config)?;
    let Some(workflow) = suspended_workflow() else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let run = super::RunId::new(304);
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
        shard.enqueue(ShardCommand::Cancel { run, reason: None }),
        Ok(())
    );
    proptest::prop_assert_eq!(shard.tick(), Ok(true));
    let response = shard.snapshot_run(run, 7);
    proptest::prop_assert_eq!(
        response,
        InspectResponse::NotFound {
            run,
            correlation: 7,
        }
    );
    Ok(())
}

#[test]
fn shard_timer_for_cancelled_run_returns_run_not_found() -> proptest::test_runner::TestCaseResult {
    let config = small_config();
    let mut shard = Shard::new(config)?;
    let Some(workflow) = suspended_workflow() else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let run = super::RunId::new(305);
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
        shard.enqueue(ShardCommand::Cancel { run, reason: None }),
        Ok(())
    );
    proptest::prop_assert_eq!(shard.tick(), Ok(true));
    proptest::prop_assert_eq!(shard.enqueue(invalid_timer_command(run)), Ok(()));
    proptest::prop_assert_eq!(shard.tick(), Err(RuntimeError::InvalidTimerFire));
    Ok(())
}

#[test]
fn shard_resume_for_cancelled_run_returns_run_not_found() -> proptest::test_runner::TestCaseResult {
    let config = small_config();
    let mut shard = Shard::new(config)?;
    let Some(workflow) = suspended_workflow() else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let run = super::RunId::new(306);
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
        shard.enqueue(ShardCommand::Cancel { run, reason: None }),
        Ok(())
    );
    proptest::prop_assert_eq!(shard.tick(), Ok(true));
    proptest::prop_assert_eq!(shard.enqueue(ShardCommand::Resume { run }), Ok(()));
    proptest::prop_assert_eq!(shard.tick(), Err(RuntimeError::RunNotFound));
    Ok(())
}

#[test]
fn shard_trace_ring_overflow_drops_events_gracefully() -> proptest::test_runner::TestCaseResult {
    let config = ShardConfig {
        command_queue_capacity: 16,
        trace_capacity: 2,
        step_budget_per_tick: 4,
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
    proptest::prop_assert_eq!(
        shard.enqueue(ShardCommand::Submit {
            run: super::RunId::new(401),
            workflow,
            caps: vb_core::capability::CapabilitySet::empty()
        }),
        Ok(())
    );
    proptest::prop_assert_eq!(shard.tick(), Ok(true));
    let Some(workflow) = finished_workflow() else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    proptest::prop_assert_eq!(
        shard.enqueue(ShardCommand::Submit {
            run: super::RunId::new(402),
            workflow,
            caps: vb_core::capability::CapabilitySet::empty()
        }),
        Ok(())
    );
    proptest::prop_assert_eq!(shard.tick(), Ok(true));
    let Some(workflow) = finished_workflow() else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    proptest::prop_assert_eq!(
        shard.enqueue(ShardCommand::Submit {
            run: super::RunId::new(403),
            workflow,
            caps: vb_core::capability::CapabilitySet::empty()
        }),
        Ok(())
    );
    proptest::prop_assert_eq!(shard.tick(), Ok(true));
    let Some(workflow) = finished_workflow() else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    proptest::prop_assert_eq!(
        shard.enqueue(ShardCommand::Submit {
            run: super::RunId::new(404),
            workflow,
            caps: vb_core::capability::CapabilitySet::empty()
        }),
        Ok(())
    );
    proptest::prop_assert_eq!(shard.tick(), Ok(true));
    let events = shard.trace_ring_mut().drain();
    proptest::prop_assert_eq!(events.len() <= 2, true);
    proptest::prop_assert_eq!(shard.trace_ring().dropped() > 0, true);
    Ok(())
}
