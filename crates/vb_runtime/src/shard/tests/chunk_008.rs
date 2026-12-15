#[test]
fn shard_duplicate_submit_after_cancel_succeeds() -> proptest::test_runner::TestCaseResult {
    let config = small_config();
    let mut shard = Shard::new(config)?;
    let Some(workflow) = suspended_workflow() else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let run = super::RunId::new(201);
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
    Ok(())
}

#[test]
fn shard_snapshot_run_for_active_run_returns_found() -> proptest::test_runner::TestCaseResult {
    let config = small_config();
    let mut shard = Shard::new(config)?;
    let Some(workflow) = suspended_workflow() else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let run = super::RunId::new(202);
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
    let response = shard.snapshot_run(run, 42);
    match response {
        InspectResponse::Found(snap) => {
            proptest::prop_assert_eq!(snap.run, run);
            proptest::prop_assert_eq!(snap.correlation, 42);
        }
        other => {
            proptest::prop_assert_eq!(
                other,
                InspectResponse::NotFound {
                    run,
                    correlation: 42
                }
            );
        }
    }
    Ok(())
}

#[test]
fn shard_snapshot_run_for_unknown_returns_not_found() -> proptest::test_runner::TestCaseResult {
    let config = small_config();
    let shard = Shard::new(config)?;
    let response = shard.snapshot_run(super::RunId::new(9999), 7);
    proptest::prop_assert_eq!(
        response,
        InspectResponse::NotFound {
            run: super::RunId::new(9999),
            correlation: 7,
        }
    );
    Ok(())
}

#[test]
fn shard_fill_queue_to_capacity_returns_queue_full() -> proptest::test_runner::TestCaseResult {
    let config = ShardConfig {
        command_queue_capacity: 2,
        trace_capacity: 4,
        step_budget_per_tick: 4,
        max_active_runs: 4,
        max_open_gates: 1024,
        policy: vb_core::policy::RuntimePolicy::Relaxed,
    };
    let shard = Shard::new(config)?;
    proptest::prop_assert_eq!(shard.enqueue(ShardCommand::Shutdown), Ok(()));
    proptest::prop_assert_eq!(shard.enqueue(ShardCommand::Shutdown), Ok(()));
    proptest::prop_assert_eq!(
        shard.enqueue(ShardCommand::Shutdown),
        Err(RuntimeError::QueueFull)
    );
    Ok(())
}

#[test]
fn adversarial_shard_ask_answered_for_unknown_run_returns_run_not_found()
-> proptest::test_runner::TestCaseResult {
    let config = small_config();
    let mut shard = Shard::new(config)?;
    let answer = AskAnswer {
        ticket: AskTicket {
            run: super::RunId::new(999),
            ask_step: vb_core::ids::StepIdx::ZERO,
            resume_step: vb_core::ids::StepIdx::new(1),

            answer_slot: vb_core::ids::SlotIdx::ZERO,
            boundary_seq: vb_storage::EventSeq::ZERO,
        },
        answer_slot: SlotIdx::new(0),
        value: vb_core::value::SlotValue::Bool(true),
        taint: vb_core::value::Taint::Clean,
        encoded_len: 0,
    };
    proptest::prop_assert_eq!(shard.enqueue(ShardCommand::AskAnswered { answer }), Ok(()));
    proptest::prop_assert_eq!(shard.tick(), Err(RuntimeError::RunNotFound));
    Ok(())
}

#[test]
fn shard_submit_two_runs_same_id_second_fails() -> proptest::test_runner::TestCaseResult {
    let config = small_config();
    let mut shard = Shard::new(config)?;
    let Some(workflow) = suspended_workflow() else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let run = super::RunId::new(203);
    proptest::prop_assert_eq!(
        shard.enqueue(ShardCommand::SubmitWithInputsAndContracts {
            run,
            workflow: workflow.clone(),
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
    proptest::prop_assert_eq!(shard.tick(), Err(RuntimeError::RunAlreadyExists));
    Ok(())
}

#[test]
fn shard_step_budget_zero_still_submits_but_does_not_drive() -> proptest::test_runner::TestCaseResult
{
    let config = ShardConfig {
        command_queue_capacity: 4,
        trace_capacity: 4,
        step_budget_per_tick: 0,
        max_active_runs: 4,
        max_open_gates: 1024,
        policy: vb_core::policy::RuntimePolicy::Relaxed,
    };
    let mut shard = Shard::new(config)?;
    let Some(workflow) = suspended_workflow() else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let run = super::RunId::new(204);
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
    proptest::prop_assert_eq!(shard.counters().snapshot().runs_submitted, 1);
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
        other => {
            proptest::prop_assert_eq!(other, None);
        }
    }
    Ok(())
}

#[test]
fn shard_multiple_cancels_idempotent_for_same_run() -> proptest::test_runner::TestCaseResult {
    let config = small_config();
    let mut shard = Shard::new(config)?;
    let Some(workflow) = suspended_workflow() else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let run = super::RunId::new(205);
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
        shard.enqueue(ShardCommand::Cancel { run, reason: None }),
        Ok(())
    );
    proptest::prop_assert_eq!(shard.tick(), Ok(true));
    proptest::prop_assert_eq!(shard.counters().snapshot().runs_failed, 1);
    Ok(())
}

#[test]
fn shard_submit_after_shutdown_is_rejected_and_never_processed()
-> proptest::test_runner::TestCaseResult {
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
            run: super::RunId::new(300),
            workflow,
            caps: vb_core::capability::CapabilitySet::empty()
        }),
        Err(RuntimeError::ShutdownInProgress)
    );
    proptest::prop_assert_eq!(shard.tick(), Ok(false));
    proptest::prop_assert_eq!(shard.counters().snapshot().runs_submitted, 0);
    Ok(())
}

#[test]
fn shard_enqueue_enforces_admitted_per_run_queue_depth() -> proptest::test_runner::TestCaseResult {
    let config = ShardConfig {
        command_queue_capacity: 4096,
        trace_capacity: 16,
        step_budget_per_tick: 4,
        max_active_runs: 4,
        max_open_gates: 1024,
        policy: vb_core::policy::RuntimePolicy::Relaxed,
    };
    let shard = Shard::new(config)?;
    let workflow = suspended_workflow()
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("suspended workflow builds"))?;
    let budget = vb_core::budget::AggregateResourceBudget::from_workflow(&workflow)?;
    let limit = budget.max_queue_depth;
    let run = super::RunId::new(302);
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
    proptest::prop_assert_eq!(shard.command_queue_pending_for(run), 1);
    let mut filled = 1u32;
    while filled < limit {
        proptest::prop_assert_eq!(
            shard.enqueue(ShardCommand::Inspect {
                run,
                correlation: u64::from(filled),
            }),
            Ok(())
        );
        filled += 1;
    }
    proptest::prop_assert_eq!(shard.command_queue_pending_for(run), limit);
    proptest::prop_assert_eq!(
        shard.enqueue(ShardCommand::Inspect {
            run,
            correlation: u64::from(limit),
        }),
        Err(RuntimeError::PerRunQueueDepthExceeded {
            run,
            pending: limit,
            limit,
        })
    );
    proptest::prop_assert_eq!(shard.command_queue_pending_for(run), limit);
    while shard.command_queue.pop().is_some() {}
    proptest::prop_assert_eq!(shard.command_queue_pending_for(run), 0);
    proptest::prop_assert_eq!(
        shard.enqueue(ShardCommand::Inspect {
            run,
            correlation: 0,
        }),
        Ok(())
    );
    Ok(())
}
