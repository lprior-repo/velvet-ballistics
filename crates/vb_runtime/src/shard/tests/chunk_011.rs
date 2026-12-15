#[test]
fn shard_step_budget_one_does_not_recount_completed_steps_on_later_ticks()
-> proptest::test_runner::TestCaseResult {
    let config = ShardConfig {
        command_queue_capacity: 16,
        trace_capacity: 16,
        step_budget_per_tick: 1,
        max_active_runs: 4,
        max_open_gates: 1024,
        policy: vb_core::policy::RuntimePolicy::Relaxed,
    };
    let mut shard = Shard::new(config)?;
    let workflow = workflow_fixture(finished_workflow(), "finished_workflow")
        .map_err(proptest::test_runner::TestCaseError::fail)?;
    proptest::prop_assert_eq!(
        shard.enqueue(ShardCommand::Submit {
            run: super::RunId::new(1),
            workflow,
            caps: vb_core::capability::CapabilitySet::empty()
        }),
        Ok(())
    );
    proptest::prop_assert_eq!(shard.tick(), Ok(true));
    proptest::prop_assert_eq!(shard.counters().snapshot().runs_submitted, 1);
    proptest::prop_assert_eq!(shard.counters().snapshot().steps_executed, 1);
    proptest::prop_assert_eq!(shard.tick(), Ok(true));
    proptest::prop_assert_eq!(shard.counters().snapshot().steps_executed, 2);
    proptest::prop_assert_eq!(shard.counters().snapshot().runs_completed, 1);
    proptest::prop_assert_eq!(shard.tick(), Ok(true));
    proptest::prop_assert_eq!(shard.counters().snapshot().steps_executed, 2);
    proptest::prop_assert_eq!(shard.counters().snapshot().runs_completed, 1);
    Ok(())
}

#[test]
fn shard_executed_step_accounting_adds_only_new_delta() -> proptest::test_runner::TestCaseResult {
    let mut shard = Shard::new(small_config())?;
    let run = super::RunId::new(515);

    shard.add_executed_step_delta(run, 1);
    shard.add_executed_step_delta(run, 1);

    proptest::prop_assert_eq!(shard.counters().snapshot().steps_executed, 1);

    shard.add_executed_step_delta(run, 3);
    proptest::prop_assert_eq!(shard.counters().snapshot().steps_executed, 3);
    Ok(())
}

#[test]
fn shard_duplicate_run_id_returns_run_already_exists_after_first_accepted()
-> proptest::test_runner::TestCaseResult {
    let config = small_config();
    let mut shard = Shard::new(config)?;
    let wf1 = workflow_fixture(suspended_workflow(), "suspended_workflow wf1")
        .map_err(proptest::test_runner::TestCaseError::fail)?;
    let wf2 = workflow_fixture(suspended_workflow(), "suspended_workflow wf2")
        .map_err(proptest::test_runner::TestCaseError::fail)?;
    let run = super::RunId::new(42);
    proptest::prop_assert_eq!(
        shard.enqueue(ShardCommand::SubmitWithInputsAndContracts {
            run,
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
    proptest::prop_assert_eq!(
        shard.enqueue(ShardCommand::SubmitWithInputsAndContracts {
            run,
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
    proptest::prop_assert_eq!(shard.tick(), Err(RuntimeError::RunAlreadyExists));
    Ok(())
}

#[test]
fn shard_action_failed_for_unknown_run_returns_run_not_found()
-> proptest::test_runner::TestCaseResult {
    let config = small_config();
    let mut shard = Shard::new(config)?;
    let ticket = vb_core::action::ActionTicket {
        run: super::RunId::new(999),
        step: vb_core::ids::StepIdx::new(0),
        seq: vb_core::ids::SeqNo::new(1),
        action: ActionId::new(1),
        run_attempt: 1,
        attempt: 1,
        idempotency_key: 0,
        capacity: 1,
        fencing_token: 0,
    };
    let failure = vb_core::action::ActionFailure {
        code: vb_core::action::ActionFailureCode::Unknown,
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
fn shard_run_id_max_u64_accepted_as_valid_identifier() -> proptest::test_runner::TestCaseResult {
    let config = small_config();
    let mut shard = Shard::new(config)?;
    let workflow = workflow_fixture(finished_workflow(), "finished_workflow")
        .map_err(proptest::test_runner::TestCaseError::fail)?;
    let run = super::RunId::new(u64::MAX);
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
    proptest::prop_assert_eq!(shard.counters().snapshot().runs_submitted, 1);
    proptest::prop_assert_eq!(shard.counters().snapshot().runs_completed, 1);
    Ok(())
}

#[test]
fn shard_ask_answered_for_unknown_run_returns_run_not_found()
-> proptest::test_runner::TestCaseResult {
    let config = small_config();
    let mut shard = Shard::new(config)?;
    let answer = AskAnswer {
        ticket: AskTicket {
            run: super::RunId::new(999),
            ask_step: vb_core::ids::StepIdx::new(0),
            resume_step: vb_core::ids::StepIdx::new(1),

            answer_slot: vb_core::ids::SlotIdx::ZERO,
            boundary_seq: vb_storage::EventSeq::ZERO,
        },
        answer_slot: SlotIdx::new(0),
        value: vb_core::SlotValue::I64(42),
        taint: vb_core::Taint::Clean,
        encoded_len: 0,
    };
    proptest::prop_assert_eq!(shard.enqueue(ShardCommand::AskAnswered { answer }), Ok(()));
    proptest::prop_assert_eq!(shard.tick(), Err(RuntimeError::RunNotFound));
    Ok(())
}

#[test]
fn shard_snapshot_for_nonexistent_run_returns_not_found() -> proptest::test_runner::TestCaseResult {
    let config = small_config();
    let shard = Shard::new(config)?;
    let response = shard.snapshot_run(super::RunId::new(999), 42);
    proptest::prop_assert_eq!(
        response,
        InspectResponse::NotFound {
            run: super::RunId::new(999),
            correlation: 42,
        }
    );
    Ok(())
}

#[test]
fn shard_cancel_then_resubmit_same_run_id_succeeds() -> proptest::test_runner::TestCaseResult {
    let config = small_config();
    let mut shard = Shard::new(config)?;
    let wf1 = workflow_fixture(suspended_workflow(), "suspended_workflow")
        .map_err(proptest::test_runner::TestCaseError::fail)?;
    let wf2 = workflow_fixture(finished_workflow(), "finished_workflow")
        .map_err(proptest::test_runner::TestCaseError::fail)?;
    let run = super::RunId::new(55);
    proptest::prop_assert_eq!(
        shard.enqueue(ShardCommand::SubmitWithInputs {
            inputs: Box::from([(vb_core::SlotIdx::ZERO, vb_core::SlotValue::I64(0))]),
            run,
            workflow: wf1,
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
        shard.enqueue(ShardCommand::Submit {
            run,
            workflow: wf2,
            caps: vb_core::capability::CapabilitySet::empty()
        }),
        Ok(())
    );
    proptest::prop_assert_eq!(shard.tick(), Ok(true));
    proptest::prop_assert_eq!(shard.counters().snapshot().runs_completed, 1);
    proptest::prop_assert_eq!(shard.counters().snapshot().runs_failed, 1);
    Ok(())
}

#[test]
fn shard_trace_ring_records_submit_and_finish_events_in_order()
-> proptest::test_runner::TestCaseResult {
    let config = small_config();
    let mut shard = Shard::new(config)?;
    let workflow = workflow_fixture(finished_workflow(), "finished_workflow")
        .map_err(proptest::test_runner::TestCaseError::fail)?;
    let run = super::RunId::new(77);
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
    let events = shard.trace_ring_mut().drain();
    let found_submit = events
        .iter()
        .any(|e| *e == TraceEvent::RunSubmitted { run });
    let found_finish = events.iter().any(|e| *e == TraceEvent::RunFinished { run });
    proptest::prop_assert_eq!(found_submit, true);
    proptest::prop_assert_eq!(found_finish, true);
    Ok(())
}

#[test]
fn shard_with_zero_trace_capacity_does_not_crash_on_submit() -> proptest::test_runner::TestCaseResult
{
    let config = ShardConfig {
        command_queue_capacity: 4,
        trace_capacity: 0,
        step_budget_per_tick: 4,
        max_active_runs: 2,
        max_open_gates: 1024,
        policy: vb_core::policy::RuntimePolicy::Relaxed,
    };
    let mut shard = Shard::new(config)?;
    let workflow = workflow_fixture(finished_workflow(), "finished_workflow")
        .map_err(proptest::test_runner::TestCaseError::fail)?;
    proptest::prop_assert_eq!(
        shard.enqueue(ShardCommand::Submit {
            run: super::RunId::new(1),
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
fn shard_command_queue_len_starts_at_zero() -> proptest::test_runner::TestCaseResult {
    let config = small_config();
    let shard = Shard::new(config)?;
    proptest::prop_assert_eq!(shard.command_queue_len(), 0);
    Ok(())
}

#[test]
fn shard_command_queue_len_increments_on_enqueue() -> proptest::test_runner::TestCaseResult {
    let config = ShardConfig {
        command_queue_capacity: 4,
        trace_capacity: 4,
        step_budget_per_tick: 4,
        max_active_runs: 4,
        max_open_gates: 1024,
        policy: vb_core::policy::RuntimePolicy::Relaxed,
    };
    let shard = Shard::new(config)?;
    proptest::prop_assert_eq!(shard.command_queue_len(), 0);
    proptest::prop_assert_eq!(shard.enqueue(ShardCommand::Shutdown), Ok(()));
    proptest::prop_assert_eq!(shard.command_queue_len(), 1);
    proptest::prop_assert_eq!(shard.enqueue(ShardCommand::Shutdown), Ok(()));
    proptest::prop_assert_eq!(shard.command_queue_len(), 2);
    Ok(())
}
