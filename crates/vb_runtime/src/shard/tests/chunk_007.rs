#[test]
fn shard_command_equality_timer_fired() {
    let deadline = std::time::Instant::now();
    let a = ShardCommand::TimerFired {
        run: super::RunId::new(1),
        generation: 1,
        deadline,
        kind: PendingTimerKind::Wait,
    };
    let b = ShardCommand::TimerFired {
        run: super::RunId::new(1),
        generation: 1,
        deadline,
        kind: PendingTimerKind::Wait,
    };
    assert_eq!(a, b);
}

#[test]
fn shard_command_equality_resume() {
    let a = ShardCommand::Resume {
        run: super::RunId::new(1),
    };
    let b = ShardCommand::Resume {
        run: super::RunId::new(1),
    };
    assert_eq!(a, b);
}

#[test]
fn shard_cancel_nonexistent_does_not_increment_failed() -> proptest::test_runner::TestCaseResult {
    let config = small_config();
    let mut shard = Shard::new(config)?;
    proptest::prop_assert_eq!(
        shard.enqueue(ShardCommand::Cancel {
            run: super::RunId::new(999),
            reason: None
        }),
        Ok(())
    );
    proptest::prop_assert_eq!(shard.tick(), Err(RuntimeError::RunNotFound));
    proptest::prop_assert_eq!(shard.counters().snapshot().runs_failed, 0);
    Ok(())
}

#[test]
fn shard_finished_workflow_sets_completed_counter() -> proptest::test_runner::TestCaseResult {
    let config = small_config();
    let mut shard = Shard::new(config)?;
    let Some(wf) = finished_workflow() else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let run = super::RunId::new(50);
    proptest::prop_assert_eq!(
        shard.enqueue(ShardCommand::Submit {
            run,
            workflow: wf,
            caps: vb_core::capability::CapabilitySet::empty()
        }),
        Ok(())
    );
    proptest::prop_assert_eq!(shard.tick(), Ok(true));
    proptest::prop_assert_eq!(shard.counters().snapshot().runs_completed, 1);
    proptest::prop_assert_eq!(shard.counters().snapshot().runs_submitted, 1);
    Ok(())
}

#[test]
fn shard_finished_workflow_produces_run_finished_trace() -> proptest::test_runner::TestCaseResult {
    let config = small_config();
    let mut shard = Shard::new(config)?;
    let Some(wf) = finished_workflow() else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let run = super::RunId::new(51);
    proptest::prop_assert_eq!(
        shard.enqueue(ShardCommand::Submit {
            run,
            workflow: wf,
            caps: vb_core::capability::CapabilitySet::empty()
        }),
        Ok(())
    );
    proptest::prop_assert_eq!(shard.tick(), Ok(true));
    let events = shard.trace_ring_mut().drain();
    let found = events.iter().any(|e| *e == TraceEvent::RunFinished { run });
    proptest::prop_assert_eq!(found, true);
    Ok(())
}

#[test]
fn shard_inspect_response_not_found_for_unknown_run() -> proptest::test_runner::TestCaseResult {
    let config = small_config();
    let mut shard = Shard::new(config)?;
    proptest::prop_assert_eq!(
        shard.enqueue(ShardCommand::Inspect {
            run: super::RunId::new(999),
            correlation: 1
        }),
        Ok(())
    );
    proptest::prop_assert_eq!(shard.tick(), Ok(true));
    proptest::prop_assert_eq!(
        shard.take_inspect_response(),
        Some(InspectResponse::NotFound {
            run: super::RunId::new(999),
            correlation: 1
        })
    );
    Ok(())
}

#[test]
fn inspect_response_found_equality() {
    let a = InspectResponse::Found(InspectSnapshot {
        run: super::RunId::new(1),
        correlation: 42,
        pc: vb_core::ids::StepIdx::new(0),
        executed: 5,
    });
    let b = InspectResponse::Found(InspectSnapshot {
        run: super::RunId::new(1),
        correlation: 42,
        pc: vb_core::ids::StepIdx::new(0),
        executed: 5,
    });
    assert_eq!(a, b);
}

#[test]
fn inspect_response_found_differs_executed() {
    let a = InspectResponse::Found(InspectSnapshot {
        run: super::RunId::new(1),
        correlation: 1,
        pc: vb_core::ids::StepIdx::new(0),
        executed: 5,
    });
    let b = InspectResponse::Found(InspectSnapshot {
        run: super::RunId::new(1),
        correlation: 1,
        pc: vb_core::ids::StepIdx::new(0),
        executed: 10,
    });
    assert_ne!(a, b);
}

#[test]
fn inspect_response_not_found_equality() {
    let a = InspectResponse::NotFound {
        run: super::RunId::new(1),
        correlation: 42,
    };
    let b = InspectResponse::NotFound {
        run: super::RunId::new(1),
        correlation: 42,
    };
    assert_eq!(a, b);
}

#[test]
fn run_state_equality() -> Result<(), String> {
    let Some(wf) = suspended_workflow() else {
        return Err("the test could not be set up".to_owned());
    };
    let frame = match vb_core::frame::RunFrame::new(
        super::RunId::new(1),
        vb_core::ids::StepIdx::ZERO,
        4,
        1,
    ) {
        Ok(f) => f,
        Err(error) => return Err(format!("frame: {error:?}")),
    };
    let state = RunState {
        run_attempt: core::num::NonZeroU16::MIN,
        registered_execution: crate::shard::types::RegisteredExecutionMode::Live,
        frame,
        workflow: wf.clone(),
        store: vb_core::value_store::ValueStore::new(),
        action_attempts: super::new_action_attempts(4),
        admission: None,
        run_started_millis: None,
        collect_states: crate::primitives::collect::CollectStates::new(),
        journal_bytes_written: 0,
        action_contracts: Box::new([]),
    };
    let frame2 = match vb_core::frame::RunFrame::new(
        super::RunId::new(1),
        vb_core::ids::StepIdx::ZERO,
        4,
        1,
    ) {
        Ok(f) => f,
        Err(error) => return Err(format!("setup: {error:?}")),
    };
    let state2 = RunState {
        run_attempt: core::num::NonZeroU16::MIN,
        registered_execution: crate::shard::types::RegisteredExecutionMode::Live,
        frame: frame2,
        workflow: wf,
        store: vb_core::value_store::ValueStore::new(),
        action_attempts: super::new_action_attempts(4),
        admission: None,
        run_started_millis: None,
        collect_states: crate::primitives::collect::CollectStates::new(),
        journal_bytes_written: 0,
        action_contracts: Box::new([]),
    };
    check_assert_eq!(state, state2);
    Ok(())
}

#[test]
fn shard_cancel_then_inspect_returns_not_found() -> proptest::test_runner::TestCaseResult {
    let config = small_config();
    let mut shard = Shard::new(config)?;
    let Some(workflow) = suspended_workflow() else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let run = super::RunId::new(200);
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
    proptest::prop_assert_eq!(
        shard.enqueue(ShardCommand::Inspect {
            run,
            correlation: 1
        }),
        Ok(())
    );
    proptest::prop_assert_eq!(shard.tick(), Ok(true));
    proptest::prop_assert_eq!(
        shard.take_inspect_response(),
        Some(InspectResponse::NotFound {
            run,
            correlation: 1
        })
    );
    Ok(())
}

#[test]
fn adversarial_shard_action_failed_for_unknown_run_returns_run_not_found()
-> proptest::test_runner::TestCaseResult {
    let config = small_config();
    let mut shard = Shard::new(config)?;
    let ticket = vb_core::action::ActionTicket {
        run: super::RunId::new(999),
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
