#[test]
fn vb1u88_shutdown_is_permanent_no_unshutdown() -> proptest::test_runner::TestCaseResult {
    let config = small_config();
    let mut shard = Shard::new(config)?;
    proptest::prop_assert_eq!(shard.enqueue(ShardCommand::Shutdown), Ok(()));
    proptest::prop_assert_eq!(shard.tick(), Ok(false));
    for _ in 0..10 {
        proptest::prop_assert_eq!(shard.tick(), Ok(false));
    }
    proptest::prop_assert_eq!(shard.is_shutting_down(), true);
    let status = shard.status();
    proptest::prop_assert_eq!(status.health, super::ShardHealth::ShuttingDown);
    Ok(())
}

#[test]
fn vb1u88_action_completion_unknown_run_not_found() -> proptest::test_runner::TestCaseResult {
    let config = small_config();
    let mut shard = Shard::new(config)?;
    let ticket = vb_core::action::ActionTicket {
        run: super::RunId::new(9999),
        step: vb_core::ids::StepIdx::ZERO,
        seq: vb_core::ids::SeqNo::ZERO,
        action: ActionId::new(0),
        run_attempt: 1,
        attempt: 1,
        idempotency_key: 0,
        capacity: 1,
        fencing_token: 0,
    };
    let output = vb_core::action::ActionOutputReady {
        output_slot: SlotIdx::ZERO,
        value: vb_core::value::SlotValue::I64(1),
        taint: vb_core::value::Taint::Clean,
        encoded_len: 0,
    };
    proptest::prop_assert_eq!(
        shard.enqueue(ShardCommand::ActionCompleted { ticket, output }),
        Ok(())
    );
    proptest::prop_assert_eq!(shard.tick(), Err(RuntimeError::RunNotFound));
    Ok(())
}

#[test]
fn vb1u88_action_failure_unknown_run_not_found() -> proptest::test_runner::TestCaseResult {
    let config = small_config();
    let mut shard = Shard::new(config)?;
    let ticket = vb_core::action::ActionTicket {
        run: super::RunId::new(9999),
        step: vb_core::ids::StepIdx::ZERO,
        seq: vb_core::ids::SeqNo::ZERO,
        action: ActionId::new(0),
        run_attempt: 1,
        attempt: 1,
        idempotency_key: 0,
        capacity: 1,
        fencing_token: 0,
    };
    let failure = vb_core::action::ActionFailure {
        code: ActionFailureCode::Timeout,
        retry_policy: VbRetryPolicy::NonRetryable,
        taint: vb_core::value::Taint::Clean,
        detail: None,
        encoded_len: 0,
    };
    proptest::prop_assert_eq!(
        shard.enqueue(ShardCommand::ActionFailed { ticket, failure }),
        Ok(())
    );
    proptest::prop_assert_eq!(shard.tick(), Err(RuntimeError::RunNotFound));
    Ok(())
}

#[test]
fn vb1u88_resume_unknown_run_not_found() -> proptest::test_runner::TestCaseResult {
    let config = small_config();
    let mut shard = Shard::new(config)?;
    proptest::prop_assert_eq!(
        shard.enqueue(ShardCommand::Resume {
            run: super::RunId::new(9999)
        }),
        Ok(())
    );
    proptest::prop_assert_eq!(shard.tick(), Err(RuntimeError::RunNotFound));
    Ok(())
}

#[test]
fn vb1u88_timer_fire_unknown_run_not_found() -> proptest::test_runner::TestCaseResult {
    let config = small_config();
    let mut shard = Shard::new(config)?;
    proptest::prop_assert_eq!(
        shard.enqueue(invalid_timer_command(super::RunId::new(9999))),
        Ok(())
    );
    proptest::prop_assert_eq!(shard.tick(), Err(RuntimeError::InvalidTimerFire));
    Ok(())
}

#[test]
fn vb1u88_ask_answer_unknown_run_not_found() -> proptest::test_runner::TestCaseResult {
    let config = small_config();
    let mut shard = Shard::new(config)?;
    let answer = AskAnswer {
        ticket: AskTicket {
            run: super::RunId::new(9999),
            ask_step: vb_core::ids::StepIdx::ZERO,
            resume_step: vb_core::ids::StepIdx::new(1),

            answer_slot: vb_core::ids::SlotIdx::ZERO,
            boundary_seq: vb_storage::EventSeq::ZERO,
        },
        answer_slot: SlotIdx::ZERO,
        value: vb_core::value::SlotValue::Bool(true),
        taint: vb_core::value::Taint::Clean,
        encoded_len: 0,
    };
    proptest::prop_assert_eq!(shard.enqueue(ShardCommand::AskAnswered { answer }), Ok(()));
    proptest::prop_assert_eq!(shard.tick(), Err(RuntimeError::RunNotFound));
    Ok(())
}

#[test]
fn vb1u88_invariant_runs_len_never_exceeds_max() -> proptest::test_runner::TestCaseResult {
    let config = ShardConfig {
        command_queue_capacity: 16,
        trace_capacity: 16,
        step_budget_per_tick: 4,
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
    for i in 0..5 {
        proptest::prop_assert_eq!(
            shard.enqueue(ShardCommand::SubmitWithInputsAndContracts {
                inputs: Box::from([(vb_core::SlotIdx::ZERO, vb_core::SlotValue::I64(0))]),
                run: super::RunId::new(i as u64),
                workflow: workflow.clone(),
                caps: test_fixtures::contract_capability_for(ActionId::new(0)),
                action_contracts: test_fixtures::contracts_through(ActionId::new(0)),
            }),
            Ok(())
        );
        let _ = shard.tick();
        let active_runs = shard.active_run_count();
        proptest::prop_assert!(
            active_runs <= config.max_active_runs,
            "active_run_count = {active_runs} should never exceed max_active_runs = {}",
            config.max_active_runs
        );
    }
    Ok(())
}

#[test]
fn vb1u88_invariant_queue_len_never_exceeds_capacity() -> proptest::test_runner::TestCaseResult {
    let config = ShardConfig {
        command_queue_capacity: 3,
        trace_capacity: 16,
        step_budget_per_tick: 4,
        max_active_runs: 4,
        max_open_gates: 1024,
        policy: vb_core::policy::RuntimePolicy::Relaxed,
    };
    let shard = Shard::new(config)?;
    for _ in 0..3 {
        proptest::prop_assert_eq!(shard.enqueue(ShardCommand::Shutdown), Ok(()));
    }
    proptest::prop_assert_eq!(
        shard.enqueue(ShardCommand::Shutdown),
        Err(RuntimeError::QueueFull)
    );
    proptest::prop_assert!(shard.command_queue.len() <= shard.command_queue.capacity());
    Ok(())
}

#[test]
fn vb1u88_invariant_no_trace_dropped_during_operation() -> proptest::test_runner::TestCaseResult {
    let config = ShardConfig {
        command_queue_capacity: 16,
        trace_capacity: 32,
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
    for i in 0..4 {
        proptest::prop_assert_eq!(
            shard.enqueue(ShardCommand::SubmitWithContracts {
                run: super::RunId::new(i as u64),
                workflow: workflow.clone(),
                caps: test_fixtures::contract_capability_for(ActionId::new(0)),
                action_contracts: test_fixtures::contracts_through(ActionId::new(0)),
            }),
            Ok(())
        );
        proptest::prop_assert_eq!(shard.tick(), Ok(true));
    }
    proptest::prop_assert_eq!(shard.trace_ring().dropped(), 0);
    Ok(())
}

#[test]
fn vb1u88_run_id_zero_handled_correctly() -> proptest::test_runner::TestCaseResult {
    let config = small_config();
    let mut shard = Shard::new(config)?;
    let Some(workflow) = finished_workflow() else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    proptest::prop_assert_eq!(
        shard.enqueue(ShardCommand::Submit {
            run: super::RunId::new(0),
            workflow,
            caps: vb_core::capability::CapabilitySet::empty()
        }),
        Ok(())
    );
    proptest::prop_assert_eq!(shard.tick(), Ok(true));
    proptest::prop_assert_eq!(shard.counters().snapshot().runs_completed, 1);
    Ok(())
}

#[test]
fn vb1u88_max_run_id_handled_correctly() -> proptest::test_runner::TestCaseResult {
    let config = small_config();
    let mut shard = Shard::new(config)?;
    let Some(workflow) = finished_workflow() else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    proptest::prop_assert_eq!(
        shard.enqueue(ShardCommand::Submit {
            run: super::RunId::new(u64::MAX),
            workflow,
            caps: vb_core::capability::CapabilitySet::empty()
        }),
        Ok(())
    );
    proptest::prop_assert_eq!(shard.tick(), Ok(true));
    proptest::prop_assert_eq!(shard.counters().snapshot().runs_completed, 1);
    Ok(())
}

#[test]
fn vb1u88_multiple_sequential_finished_runs_no_leakage() -> proptest::test_runner::TestCaseResult {
    let config = small_config();
    let mut shard = Shard::new(config)?;
    let Some(workflow) = finished_workflow() else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    for i in 0..10 {
        let run_id = super::RunId::new(i);
        proptest::prop_assert_eq!(
            shard.enqueue(ShardCommand::SubmitWithContracts {
                run: run_id,
                workflow: workflow.clone(),
                caps: test_fixtures::contract_capability_for(ActionId::new(0)),
                action_contracts: test_fixtures::contracts_through(ActionId::new(0)),
            }),
            Ok(())
        );
        proptest::prop_assert_eq!(shard.tick(), Ok(true));
        proptest::prop_assert_eq!(shard.run_state_get(run_id), None);
    }
    proptest::prop_assert_eq!(shard.counters().snapshot().runs_completed, 10);
    proptest::prop_assert_eq!(shard.counters().snapshot().runs_failed, 0);
    Ok(())
}
