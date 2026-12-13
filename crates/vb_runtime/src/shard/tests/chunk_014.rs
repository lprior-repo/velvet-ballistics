
#[test]
fn shard_action_completed_full_writes_slot_and_advances() {
    let config = small_config();
    let mut shard = Shard::new(config).expect("valid test configuration");
    let Some(workflow) = suspended_workflow() else {
        return;
    };
    let run = super::RunId::new(730);
    assert_eq!(
        shard.enqueue(ShardCommand::SubmitWithInputsAndContracts {
            run: run,
            workflow: workflow,
            caps: test_fixtures::contract_capability_for(ActionId::new(0)),
            action_contracts: test_fixtures::contracts_through(ActionId::new(0)),
            inputs: Box::from([(SlotIdx::ZERO, SlotValue::I64(0))])
        }),
        Ok(())
    );
    assert_eq!(shard.tick(), Ok(true));

    let ticket = action_ticket(run, vb_core::ids::StepIdx::ZERO);
    let output = vb_core::action::ActionOutputReady {
        output_slot: SlotIdx::new(0),
        value: vb_core::value::SlotValue::I64(42),
        taint: vb_core::value::Taint::Clean,
        encoded_len: 2,
    };
    assert_eq!(
        shard.enqueue(ShardCommand::ActionCompleted { ticket, output }),
        Ok(())
    );
    assert_eq!(shard.tick(), Ok(true));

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
    assert_eq!(found_action, true);
    assert_eq!(found_slot, true);
}

#[test]
fn shard_action_completed_full_with_wrong_step_returns_invalid_completion() {
    let config = small_config();
    let mut shard = Shard::new(config).expect("valid test configuration");
    let Some(workflow) = suspended_workflow() else {
        return;
    };
    let run = super::RunId::new(731);
    assert_eq!(
        shard.enqueue(ShardCommand::SubmitWithInputsAndContracts {
            run: run,
            workflow: workflow,
            caps: test_fixtures::contract_capability_for(ActionId::new(0)),
            action_contracts: test_fixtures::contracts_through(ActionId::new(0)),
            inputs: Box::from([(SlotIdx::ZERO, SlotValue::I64(0))])
        }),
        Ok(())
    );
    assert_eq!(shard.tick(), Ok(true));

    let ticket = vb_core::action::ActionTicket {
        run,
        step: vb_core::ids::StepIdx::new(99),
        seq: vb_core::ids::SeqNo::ZERO,
        action: ActionId::new(0),
        run_attempt: 1,
        attempt: 1,
        idempotency_key: 0,
        capacity: 1,
     fencing_token: 0, };
    let output = vb_core::action::ActionOutputReady {
        output_slot: SlotIdx::new(0),
        value: vb_core::value::SlotValue::I64(1),
        taint: vb_core::value::Taint::Clean,
        encoded_len: 8,
    };
    assert_eq!(
        shard.enqueue(ShardCommand::ActionCompleted { ticket, output }),
        Ok(())
    );
    assert_eq!(shard.tick(), Err(RuntimeError::InvalidActionCompletion));
}


#[test]
fn shard_action_failure_retryable_with_retry_check_retries_action() {
    let config = small_config();
    let mut shard = Shard::new(config).expect("valid test configuration");
    let Some(workflow) = do_with_retry_workflow() else {
        return;
    };
    let run = super::RunId::new(740);
    assert_eq!(
        shard.enqueue(ShardCommand::SubmitWithInputsAndContracts {
            run: run,
            workflow: workflow,
            caps: test_fixtures::contract_capability_for(ActionId::new(0)),
            action_contracts: test_fixtures::contracts_through(ActionId::new(0)),
            inputs: Box::from([(SlotIdx::ZERO, SlotValue::I64(0))])
        }),
        Ok(())
    );
    assert_eq!(shard.tick(), Ok(true));

    let ticket = pending_action_ticket(&shard, run, vb_core::ids::StepIdx::new(1), 1);
    assert_eq!(
        shard.enqueue(ShardCommand::ActionFailed {
            ticket,
            failure: retryable_failure(),
        }),
        Ok(())
    );
    assert_eq!(shard.tick(), Ok(true));

    let events = shard.trace_ring_mut().drain();
    let found_action_failed = events.iter().any(|e| {
        *e == TraceEvent::ActionFailed {
            run,
            step: vb_core::ids::StepIdx::new(1),
            code: ActionFailureCode::Timeout,
        }
    });
    assert_eq!(found_action_failed, true);

    assert_eq!(
        shard.enqueue(ShardCommand::Inspect {
            run,
            correlation: 1
        }),
        Ok(())
    );
    assert_eq!(shard.tick(), Ok(true));
    match shard.take_inspect_response() {
        Some(InspectResponse::Found(snap)) => {
            assert_eq!(snap.run, run);
        }
        other => assert_eq!(other, None),
    }
}

#[test]
fn shard_action_failure_retryable_exhaustion_fails_run() {
    let config = small_config();
    let mut shard = Shard::new(config).expect("valid test configuration");
    let Some(workflow) = do_with_retry_workflow() else {
        return;
    };
    let run = super::RunId::new(741);
    assert_eq!(
        shard.enqueue(ShardCommand::SubmitWithInputsAndContracts {
            run: run,
            workflow: workflow,
            caps: test_fixtures::contract_capability_for(ActionId::new(0)),
            action_contracts: test_fixtures::contracts_through(ActionId::new(0)),
            inputs: Box::from([(SlotIdx::ZERO, SlotValue::I64(0))])
        }),
        Ok(())
    );
    assert_eq!(shard.tick(), Ok(true));

    let ticket1 = pending_action_ticket(&shard, run, vb_core::ids::StepIdx::new(1), 1);
    assert_eq!(
        shard.enqueue(ShardCommand::ActionFailed {
            ticket: ticket1,
            failure: retryable_failure(),
        }),
        Ok(())
    );
    assert_eq!(shard.tick(), Ok(true));

    let ticket2 = pending_action_ticket(&shard, run, vb_core::ids::StepIdx::new(1), 2);
    assert_eq!(
        shard.enqueue(ShardCommand::ActionFailed {
            ticket: ticket2,
            failure: retryable_failure(),
        }),
        Ok(())
    );
    assert_eq!(shard.tick(), Ok(true));

    assert_eq!(shard.counters().snapshot().runs_failed, 1);
    assert_eq!(shard.counters().snapshot().runs_completed, 0);
}

#[test]
fn shard_action_failure_non_retryable_without_handler_fails_run() {
    let config = small_config();
    let mut shard = Shard::new(config).expect("valid test configuration");
    let Some(workflow) = suspended_workflow() else {
        return;
    };
    let run = super::RunId::new(742);
    assert_eq!(
        shard.enqueue(ShardCommand::SubmitWithInputsAndContracts {
            run: run,
            workflow: workflow,
            caps: test_fixtures::contract_capability_for(ActionId::new(0)),
            action_contracts: test_fixtures::contracts_through(ActionId::new(0)),
            inputs: Box::from([(SlotIdx::ZERO, SlotValue::I64(0))])
        }),
        Ok(())
    );
    assert_eq!(shard.tick(), Ok(true));

    let ticket = action_ticket(run, vb_core::ids::StepIdx::ZERO);
    let failure = vb_core::action::ActionFailure {
        code: ActionFailureCode::Rejected,
        retry_policy: vb_core::action::RetryPolicy::NonRetryable,
        taint: vb_core::value::Taint::Clean,
        detail: None,
        encoded_len: 0,
    };
    assert_eq!(
        shard.enqueue(ShardCommand::ActionFailed { ticket, failure }),
        Ok(())
    );
    assert_eq!(shard.tick(), Ok(true));
    assert_eq!(shard.counters().snapshot().runs_failed, 1);
}

#[test]
fn shard_action_completion_with_superseded_fencing_token_is_rejected() {
    let config = small_config();
    let mut shard = Shard::new(config).expect("valid test configuration");
    let Some(workflow) = do_with_retry_workflow() else {
        return;
    };
    let run = super::RunId::new(744);
    assert_eq!(
        shard.enqueue(ShardCommand::SubmitWithInputsAndContracts {
            run: run,
            workflow: workflow,
            caps: test_fixtures::contract_capability_for(ActionId::new(0)),
            action_contracts: test_fixtures::contracts_through(ActionId::new(0)),
            inputs: Box::from([(SlotIdx::ZERO, SlotValue::I64(0))])
        }),
        Ok(())
    );
    assert_eq!(shard.tick(), Ok(true));

    let first = pending_action_ticket(&shard, run, vb_core::ids::StepIdx::new(1), 1);
    assert!(first.fencing_token > 0, "issuance must mint a token");

    let reissued_token = shard.fencing_tokens.mint(run);
    assert!(reissued_token > first.fencing_token);
    let reissued = vb_core::action::ActionTicket {
        fencing_token: reissued_token,
        ..first
    };
    assert!(shard.pending_action_insert(run, reissued).is_ok());

    let output = vb_core::action::ActionOutputReady {
        output_slot: SlotIdx::new(0),
        value: SlotValue::I64(1),
        taint: vb_core::value::Taint::Clean,
        encoded_len: 8,
    };
    assert_eq!(
        shard.enqueue(ShardCommand::ActionCompleted {
            ticket: first,
            output,
        }),
        Ok(())
    );
    assert_eq!(
        shard.tick(),
        Err(RuntimeError::StaleFencingToken {
            incoming: first.fencing_token,
        })
    );
}
