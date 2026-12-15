#[test]
fn shard_frame_pool_metrics_after_submit_and_finish() -> proptest::test_runner::TestCaseResult {
    let config = small_config();
    let mut shard = Shard::new(config)?;

    let (free, total) = shard.frame_pool_metrics();
    proptest::prop_assert_eq!(free, 0);
    proptest::prop_assert_eq!(total, 0);

    let Some(wf) = finished_workflow() else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    proptest::prop_assert_eq!(
        shard.enqueue(ShardCommand::SubmitWithContracts {
            run: super::RunId::new(980),
            workflow: wf,
            caps: test_fixtures::contract_capability_for(ActionId::new(0)),
            action_contracts: test_fixtures::contracts_through(ActionId::new(0)),
        }),
        Ok(())
    );
    proptest::prop_assert_eq!(shard.tick(), Ok(true));
    proptest::prop_assert_eq!(shard.counters().snapshot().runs_completed, 1);

    let (free_after, total_after) = shard.frame_pool_metrics();
    proptest::prop_assert!(
        free_after >= 1,
        "expected at least 1 free frame, got {free_after}"
    );
    proptest::prop_assert!(
        total_after >= 1,
        "expected at least 1 total capacity, got {total_after}"
    );
    Ok(())
}

#[test]
fn shard_snapshot_after_error_handler_finish() -> proptest::test_runner::TestCaseResult {
    let config = small_config();
    let mut shard = Shard::new(config)?;
    let Some(wf) = action_with_error_handler_workflow() else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let run = super::RunId::new(990);

    proptest::prop_assert_eq!(
        shard.enqueue(ShardCommand::SubmitWithInputsAndContracts {
            run,
            workflow: wf,
            caps: test_fixtures::contract_capability_for(ActionId::new(0)),
            inputs: Box::from([(SlotIdx::ZERO, SlotValue::I64(0))]),
            action_contracts: crate::shard::tests::test_fixtures::contracts_through(
                vb_core::ActionId::new(0)
            )
        }),
        Ok(())
    );
    proptest::prop_assert_eq!(shard.tick(), Ok(true));

    let ticket = pending_action_ticket(&shard, run, vb_core::ids::StepIdx::new(1), 1);
    let failure = vb_core::action::ActionFailure {
        code: vb_core::ActionFailureCode::Timeout,
        retry_policy: VbRetryPolicy::NonRetryable,
        taint: vb_core::value::Taint::Clean,
        detail: None,
        encoded_len: 0,
    };
    proptest::prop_assert_eq!(
        shard.enqueue(ShardCommand::ActionFailed { ticket, failure }),
        Ok(())
    );
    proptest::prop_assert_eq!(shard.tick(), Ok(true));
    proptest::prop_assert_eq!(shard.counters().snapshot().runs_completed, 1);

    let response = shard.snapshot_run(run, 1);
    proptest::prop_assert_eq!(
        response,
        InspectResponse::NotFound {
            run,
            correlation: 1,
        }
    );
    Ok(())
}

#[test]
fn shard_capacity_one_submit_cancel_submit_sequence() -> proptest::test_runner::TestCaseResult {
    let config = ShardConfig {
        command_queue_capacity: 16,
        trace_capacity: 16,
        step_budget_per_tick: 8,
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
    let run1 = super::RunId::new(1000);
    proptest::prop_assert_eq!(
        shard.enqueue(ShardCommand::SubmitWithInputsAndContracts {
            inputs: Box::from([(vb_core::SlotIdx::ZERO, vb_core::SlotValue::I64(0))]),
            run: run1,
            workflow: wf1,
            caps: test_fixtures::contract_capability_for(ActionId::new(0)),
            action_contracts: test_fixtures::contracts_through(ActionId::new(0)),
        }),
        Ok(())
    );
    proptest::prop_assert_eq!(shard.tick(), Ok(true));

    proptest::prop_assert_eq!(
        shard.enqueue(ShardCommand::Cancel {
            run: run1,
            reason: None
        }),
        Ok(())
    );
    proptest::prop_assert_eq!(shard.tick(), Ok(true));

    let Some(wf2) = finished_workflow() else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let run2 = super::RunId::new(1001);
    proptest::prop_assert_eq!(
        shard.enqueue(ShardCommand::SubmitWithContracts {
            run: run2,
            workflow: wf2,
            caps: test_fixtures::contract_capability_for(ActionId::new(0)),
            action_contracts: test_fixtures::contracts_through(ActionId::new(0)),
        }),
        Ok(())
    );
    proptest::prop_assert_eq!(shard.tick(), Ok(true));
    proptest::prop_assert_eq!(shard.counters().snapshot().runs_completed, 1);
    proptest::prop_assert_eq!(shard.counters().snapshot().runs_failed, 1);
    proptest::prop_assert_eq!(shard.counters().snapshot().runs_submitted, 2);
    Ok(())
}

#[test]
fn shard_pending_timer_fields_are_correct() -> proptest::test_runner::TestCaseResult {
    let config = small_config();
    let mut shard = Shard::new(config)?;
    let Some(workflow) = timed_wait_then_finish_workflow() else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let run = super::RunId::new(1010);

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

    let timer = shard.pending_timer_get(run);
    match timer {
        Some(t) => {
            proptest::prop_assert_eq!(t.step, vb_core::ids::StepIdx::new(1));
            proptest::prop_assert_eq!(t.kind, super::types::PendingTimerKind::Wait);
        }
        None => proptest::prop_assert!(false, "expected pending timer"),
    }
    Ok(())
}

#[test]
fn shard_ask_answered_with_i64_value() -> proptest::test_runner::TestCaseResult {
    let config = small_config();
    let mut shard = Shard::new(config)?;
    let Some(workflow) = ask_then_finish_workflow() else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let run = super::RunId::new(1020);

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

    let ticket = shard
        .lookup_pending_ask_ticket(run, vb_core::ids::StepIdx::new(2))
        .ok_or_else(|| {
            proptest::test_runner::TestCaseError::fail("suspended ask must issue a ticket")
        })?;
    let answer = AskAnswer {
        ticket,
        answer_slot: SlotIdx::new(2),
        value: vb_core::value::SlotValue::I64(12345),
        taint: vb_core::value::Taint::Clean,
        encoded_len: 0,
    };
    proptest::prop_assert_eq!(shard.enqueue(ShardCommand::AskAnswered { answer }), Ok(()));
    proptest::prop_assert_eq!(shard.tick(), Ok(true));

    proptest::prop_assert_eq!(shard.counters().snapshot().runs_completed, 1);
    proptest::prop_assert_eq!(shard.counters().snapshot().runs_failed, 0);
    proptest::prop_assert_eq!(shard.pending_timer_count(), 0);
    Ok(())
}

#[test]
fn shard_config_new_at_max_capacity_boundary() {
    let result = ShardConfig::new(
        MAX_COMMAND_QUEUE_CAPACITY,
        16,
        100,
        4,
        4,
        vb_core::policy::RuntimePolicy::Relaxed,
    );
    assert_eq!(
        result,
        Ok(ShardConfig {
            command_queue_capacity: MAX_COMMAND_QUEUE_CAPACITY,
            trace_capacity: 16,
            step_budget_per_tick: 100,
            max_active_runs: 4,
            max_open_gates: 4,
            policy: vb_core::policy::RuntimePolicy::Relaxed,
        })
    );
    assert_eq!(
        result.map(|config| config.command_queue_capacity),
        Ok(MAX_COMMAND_QUEUE_CAPACITY)
    );
}

#[test]
fn shard_config_new_at_minimum_capacity() {
    let result = ShardConfig::new(1, 1, 1, 1, 1, vb_core::policy::RuntimePolicy::Relaxed);
    assert_eq!(
        result,
        Ok(ShardConfig {
            command_queue_capacity: 1,
            trace_capacity: 1,
            step_budget_per_tick: 1,
            max_active_runs: 1,
            max_open_gates: 1,
            policy: vb_core::policy::RuntimePolicy::Relaxed,
        })
    );
}
