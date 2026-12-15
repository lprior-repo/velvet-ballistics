#[test]
fn shard_action_completed_full_writes_slot_and_advances() -> proptest::test_runner::TestCaseResult {
    let config = small_config();
    let mut shard = Shard::new(config)?;
    let Some(workflow) = suspended_workflow() else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let run = super::RunId::new(730);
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

    let ticket = action_ticket(run, vb_core::ids::StepIdx::ZERO);
    let output = vb_core::action::ActionOutputReady {
        output_slot: SlotIdx::new(0),
        value: vb_core::value::SlotValue::I64(42),
        taint: vb_core::value::Taint::Clean,
        encoded_len: 2,
    };
    proptest::prop_assert_eq!(
        shard.enqueue(ShardCommand::ActionCompleted { ticket, output }),
        Ok(())
    );
    proptest::prop_assert_eq!(shard.tick(), Ok(true));

    let events = shard.trace_ring_mut().drain();
    let found_action = events.iter().any(|e| {
        *e == TraceEvent::ActionCompleted {
            run,
            step: vb_core::ids::StepIdx::ZERO,
        }
    });
    let found_slot = events.iter().any(|e| {
        matches!(e,
            TraceEvent::SlotWritten { run: r, slot, .. }
            if *r == run && *slot == SlotIdx::new(0)
        )
    });
    proptest::prop_assert_eq!(found_action, true);
    proptest::prop_assert_eq!(found_slot, true);
    Ok(())
}

#[test]
fn shard_action_completed_full_with_wrong_step_returns_invalid_completion()
-> proptest::test_runner::TestCaseResult {
    let config = small_config();
    let mut shard = Shard::new(config)?;
    let Some(workflow) = suspended_workflow() else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let run = super::RunId::new(731);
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
        step: vb_core::ids::StepIdx::new(99),
        seq: vb_core::ids::SeqNo::ZERO,
        action: ActionId::new(0),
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
fn shard_action_failure_retryable_with_retry_check_retries_action()
-> proptest::test_runner::TestCaseResult {
    let config = small_config();
    let mut shard = Shard::new(config)?;
    let Some(workflow) = do_with_retry_workflow() else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let run = super::RunId::new(740);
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

    let ticket = pending_action_ticket(&shard, run, vb_core::ids::StepIdx::new(1), 1);
    proptest::prop_assert_eq!(
        shard.enqueue(ShardCommand::ActionFailed {
            ticket,
            failure: retryable_failure(),
        }),
        Ok(())
    );
    proptest::prop_assert_eq!(shard.tick(), Ok(true));

    let events = shard.trace_ring_mut().drain();
    let found_action_failed = events.iter().any(|e| {
        *e == TraceEvent::ActionFailed {
            run,
            step: vb_core::ids::StepIdx::new(1),
            code: ActionFailureCode::Timeout,
        }
    });
    proptest::prop_assert_eq!(found_action_failed, true);

    proptest::prop_assert_eq!(
        shard.enqueue(ShardCommand::Inspect {
            run,
            correlation: 1
        }),
        Ok(())
    );
    proptest::prop_assert_eq!(shard.tick(), Ok(true));
    match shard.take_inspect_response() {
        Some(InspectResponse::Found(snap)) => {
            proptest::prop_assert_eq!(snap.run, run);
        }
        other => proptest::prop_assert_eq!(other, None),
    }
    Ok(())
}

#[test]
fn shard_action_failure_retryable_exhaustion_fails_run() -> proptest::test_runner::TestCaseResult {
    let config = small_config();
    let mut shard = Shard::new(config)?;
    let Some(workflow) = do_with_retry_workflow() else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let run = super::RunId::new(741);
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

    let ticket1 = pending_action_ticket(&shard, run, vb_core::ids::StepIdx::new(1), 1);
    proptest::prop_assert_eq!(
        shard.enqueue(ShardCommand::ActionFailed {
            ticket: ticket1,
            failure: retryable_failure(),
        }),
        Ok(())
    );
    proptest::prop_assert_eq!(shard.tick(), Ok(true));

    let ticket2 = pending_action_ticket(&shard, run, vb_core::ids::StepIdx::new(1), 2);
    proptest::prop_assert_eq!(
        shard.enqueue(ShardCommand::ActionFailed {
            ticket: ticket2,
            failure: retryable_failure(),
        }),
        Ok(())
    );
    proptest::prop_assert_eq!(shard.tick(), Ok(true));

    proptest::prop_assert_eq!(shard.counters().snapshot().runs_failed, 1);
    proptest::prop_assert_eq!(shard.counters().snapshot().runs_completed, 0);
    Ok(())
}

#[test]
fn shard_action_failure_non_retryable_without_handler_fails_run()
-> proptest::test_runner::TestCaseResult {
    let config = small_config();
    let mut shard = Shard::new(config)?;
    let Some(workflow) = suspended_workflow() else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let run = super::RunId::new(742);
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

    let ticket = action_ticket(run, vb_core::ids::StepIdx::ZERO);
    let failure = vb_core::action::ActionFailure {
        code: ActionFailureCode::Rejected,
        retry_policy: vb_core::action::RetryPolicy::NonRetryable,
        taint: vb_core::value::Taint::Clean,
        detail: None,
        encoded_len: 0,
    };
    proptest::prop_assert_eq!(
        shard.enqueue(ShardCommand::ActionFailed { ticket, failure }),
        Ok(())
    );
    proptest::prop_assert_eq!(shard.tick(), Ok(true));
    proptest::prop_assert_eq!(shard.counters().snapshot().runs_failed, 1);
    Ok(())
}

#[test]
fn shard_action_completion_with_superseded_fencing_token_is_rejected()
-> proptest::test_runner::TestCaseResult {
    let config = small_config();
    let mut shard = Shard::new(config)?;
    let Some(workflow) = do_with_retry_workflow() else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let run = super::RunId::new(744);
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

    let first = pending_action_ticket(&shard, run, vb_core::ids::StepIdx::new(1), 1);
    proptest::prop_assert!(first.fencing_token > 0, "issuance must mint a token");

    let reissued_token = shard.fencing_tokens.mint(run);
    proptest::prop_assert!(reissued_token > first.fencing_token);
    let reissued = vb_core::action::ActionTicket {
        fencing_token: reissued_token,
        ..first
    };
    proptest::prop_assert_eq!(shard.pending_action_insert(run, reissued), Ok(Some(first)));

    let output = vb_core::action::ActionOutputReady {
        output_slot: SlotIdx::new(0),
        value: SlotValue::I64(1),
        taint: vb_core::value::Taint::Clean,
        encoded_len: 8,
    };
    proptest::prop_assert_eq!(
        shard.enqueue(ShardCommand::ActionCompleted {
            ticket: first,
            output,
        }),
        Ok(())
    );
    proptest::prop_assert_eq!(
        shard.tick(),
        Err(RuntimeError::StaleFencingToken {
            incoming: first.fencing_token,
        })
    );
    Ok(())
}
