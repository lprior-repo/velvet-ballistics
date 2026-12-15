#[test]
fn ask_timer_fire_fails_run_when_no_answer() -> proptest::test_runner::TestCaseResult {
    let mut shard = Shard::new(small_config())?;
    let Some(wf) = ask_workflow() else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let run = RunId::new(500);
    proptest::prop_assert_eq!(
        shard.enqueue(ShardCommand::SubmitWithContracts {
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
    proptest::prop_assert_eq!(shard.pending_timer_count(), 1);
    proptest::prop_assert_eq!(shard.enqueue(timer_command(&shard, run)?), Ok(()));
    proptest::prop_assert_eq!(shard.tick(), Ok(true));
    proptest::prop_assert_eq!(shard.counters().snapshot().runs_failed, 1);
    proptest::prop_assert_eq!(shard.pending_timer_count(), 0);
    Ok(())
}

#[test]
fn multiple_submits_fill_to_capacity_then_reject() -> proptest::test_runner::TestCaseResult {
    let config = ShardConfig {
        command_queue_capacity: 16,
        trace_capacity: 16,
        step_budget_per_tick: 4,
        max_active_runs: 2,
        max_open_gates: 1024,
        policy: vb_core::policy::RuntimePolicy::Relaxed,
    };
    let mut shard = Shard::new(config)?;
    submit_run(
        &mut shard,
        RunId::new(0),
        require_workflow("suspended", suspended_workflow())
            .map_err(proptest::test_runner::TestCaseError::fail)?,
        &[(SlotIdx::ZERO, SlotValue::I64(0))],
    );
    submit_run(
        &mut shard,
        RunId::new(1),
        require_workflow("suspended", suspended_workflow())
            .map_err(proptest::test_runner::TestCaseError::fail)?,
        &[(SlotIdx::ZERO, SlotValue::I64(0))],
    );
    proptest::prop_assert_eq!(shard.active_run_count(), 2);
    let wf = require_workflow("suspended", suspended_workflow())
        .map_err(proptest::test_runner::TestCaseError::fail)?;
    proptest::prop_assert_eq!(
        shard.enqueue(ShardCommand::SubmitWithInputs {
            inputs: Box::from([(vb_core::SlotIdx::ZERO, vb_core::SlotValue::I64(0))]),
            run: RunId::new(99),
            workflow: wf,
            caps: CapabilitySet::empty(),
        }),
        Ok(())
    );
    proptest::prop_assert_eq!(
        shard.tick(),
        Err(RuntimeError::ActiveRunCapacityExceeded { capacity: 2 })
    );
    Ok(())
}

#[test]
fn red_ask_answer_secret_redaction() -> proptest::test_runner::TestCaseResult {
    let mut shard = Shard::new(small_config())?;
    let wf = require_workflow("ask", ask_workflow())
        .map_err(proptest::test_runner::TestCaseError::fail)?;
    let run = RunId::new(2);
    proptest::prop_assert_eq!(
        shard.enqueue(ShardCommand::SubmitWithContracts {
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
    let ticket = shard
        .lookup_pending_ask_ticket(run, StepIdx::new(2))
        .ok_or_else(|| {
            proptest::test_runner::TestCaseError::fail("suspended ask must issue a ticket")
        })?;
    let answer = AskAnswer {
        ticket,
        answer_slot: SlotIdx::new(2),
        value: SlotValue::Symbol(vb_core::ids::SymbolId::new(9999)),
        taint: Taint::Secret,
        encoded_len: 0,
    };
    proptest::prop_assert_eq!(shard.enqueue(ShardCommand::AskAnswered { answer }), Ok(()));
    proptest::prop_assert_eq!(shard.tick(), Err(RuntimeError::SecretResultNotAllowed));
    Ok(())
}

#[test]
fn red_ask_answer_payload_size_one_byte_over() -> proptest::test_runner::TestCaseResult {
    let mut shard = Shard::new(small_config())?;
    let wf = require_workflow("ask", ask_workflow())
        .map_err(proptest::test_runner::TestCaseError::fail)?;
    let max_size = wf.resource_contract().max_ipc_payload_bytes;
    let run = RunId::new(12);
    proptest::prop_assert_eq!(
        shard.enqueue(ShardCommand::SubmitWithContracts {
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
    let ticket = shard
        .lookup_pending_ask_ticket(run, StepIdx::new(2))
        .ok_or_else(|| {
            proptest::test_runner::TestCaseError::fail("suspended ask must issue a ticket")
        })?;
    let Some(encoded_len) = max_size.checked_add(1) else {
        return Err(proptest::test_runner::TestCaseError::fail(String::from(
            "max_ipc_payload_bytes overflowed",
        )));
    };
    let answer = AskAnswer {
        ticket,
        answer_slot: SlotIdx::new(2),
        value: SlotValue::Blob(vb_core::ids::BlobId::new(u64::MAX)),
        taint: Taint::Clean,
        encoded_len,
    };
    proptest::prop_assert_eq!(shard.enqueue(ShardCommand::AskAnswered { answer }), Ok(()));
    proptest::prop_assert_eq!(
        shard.tick(),
        Err(RuntimeError::IpcPayloadSizeExceeded {
            size: encoded_len,
            max: max_size,
        })
    );
    Ok(())
}
