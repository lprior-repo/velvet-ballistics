fn timed_ask_without_answer_workflow() -> Option<vb_core::workflow::CompiledWorkflow> {
    let set_prompt = vb_core::workflow::node(
        vb_core::ids::StepIdx::ZERO,
        CompiledNodeKind::SetConst {
            value: ConstIdx::new(0),
        },
        Some(SlotIdx::ZERO),
        Some(vb_core::ids::StepIdx::new(1)),
    );
    let set_timeout = vb_core::workflow::node(
        vb_core::ids::StepIdx::new(1),
        CompiledNodeKind::SetConst {
            value: ConstIdx::new(1),
        },
        Some(SlotIdx::new(1)),
        Some(vb_core::ids::StepIdx::new(2)),
    );
    let ask = vb_core::workflow::node(
        vb_core::ids::StepIdx::new(2),
        CompiledNodeKind::Ask {
            prompt: SlotIdx::ZERO,
            timeout_slot: Some(SlotIdx::new(1)).into(),
        },
        Some(vb_core::ids::SlotIdx::new(2)),
        Some(vb_core::ids::StepIdx::new(3)),
    );
    let resume = vb_core::workflow::node(
        vb_core::ids::StepIdx::new(3),
        CompiledNodeKind::AskResume {
            answer: SlotIdx::new(2),
        },
        None,
        Some(vb_core::ids::StepIdx::new(4)),
    );
    let finish = vb_core::workflow::node(
        vb_core::ids::StepIdx::new(4),
        CompiledNodeKind::Finish {
            result: SlotIdx::new(2),
        },
        None,
        None,
    );
    let parts = WorkflowParts {
        semantic_source_identity: None,
        source_metadata: None,
        name: Box::from("timed_ask_without_answer"),
        digest: WorkflowDigest::from_bytes([5; 32]),
        nodes: Box::from([set_prompt, set_timeout, ask, resume, finish]),
        expressions: Box::from([]),
        accessors: Box::from([]),
        constants: Box::from([
            vb_core::value::ConstValue::Symbol(vb_core::ids::SymbolId::new(1)),
            vb_core::value::ConstValue::I64(10),
        ]),
        slot_count: 3,
        symbols_count: 2,
        entry: vb_core::ids::StepIdx::ZERO,
        step_names: Box::from([]),
        resource_contract: ResourceContract::DEFAULT,
        input_slots: Box::from([]),
    };
    vb_core::workflow::CompiledWorkflow::try_from_parts(parts).ok()
}

fn small_config() -> ShardConfig {
    ShardConfig {
        command_queue_capacity: 16,
        trace_capacity: 16,
        step_budget_per_tick: 4,
        max_active_runs: 4,
        max_open_gates: 1024,
        policy: vb_core::policy::RuntimePolicy::Relaxed,
    }
}

fn workflow_fixture(
    workflow: Option<vb_core::workflow::CompiledWorkflow>,
    name: &'static str,
) -> Result<vb_core::workflow::CompiledWorkflow, String> {
    workflow.ok_or_else(|| {
        let mut message = name.to_owned();
        message.push_str(" fixture must build");
        message
    })
}

#[test]
fn finished_run_releases_frame_to_dimension_pool() -> proptest::test_runner::TestCaseResult {
    let config = small_config();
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

    let available = shard.frame_pools.get(&(2, 1)).map(FramePool::available);
    proptest::prop_assert_eq!(available, Some(4));
    Ok(())
}

#[test]
fn cancelled_run_releases_frame_to_dimension_pool() -> proptest::test_runner::TestCaseResult {
    let config = small_config();
    let mut shard = Shard::new(config)?;
    let workflow = workflow_fixture(suspended_workflow(), "suspended_workflow")
        .map_err(proptest::test_runner::TestCaseError::fail)?;
    let shape = (workflow.node_count(), workflow.slot_count());
    proptest::prop_assert_eq!(shape, (2, 1));
    let run = super::RunId::new(11);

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
    proptest::prop_assert_eq!(
        shard.frame_pools.get(&shape).map(FramePool::available),
        Some(3)
    );

    proptest::prop_assert_eq!(
        shard.enqueue(ShardCommand::Cancel { run, reason: None }),
        Ok(())
    );
    proptest::prop_assert_eq!(shard.tick(), Ok(true));
    proptest::prop_assert_eq!(
        shard.frame_pools.get(&shape).map(FramePool::available),
        Some(4)
    );
    Ok(())
}

#[test]
fn cancel_cleans_pending_timer() -> proptest::test_runner::TestCaseResult {
    let config = small_config();
    let mut shard = Shard::new(config)?;
    let workflow = workflow_fixture(timed_wait_then_finish_workflow(), "timed_wait_then_finish")
        .map_err(proptest::test_runner::TestCaseError::fail)?;
    let run = super::RunId::new(12);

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
    proptest::prop_assert_eq!(shard.pending_timer_count(), 1);
    proptest::prop_assert_eq!(
        shard.enqueue(ShardCommand::Cancel { run, reason: None }),
        Ok(())
    );
    proptest::prop_assert_eq!(shard.tick(), Ok(true));

    proptest::prop_assert_eq!(shard.pending_timer_count(), 0);
    Ok(())
}

#[test]
fn finish_cleans_pending_timer_after_timer_fire() -> proptest::test_runner::TestCaseResult {
    let config = small_config();
    let mut shard = Shard::new(config)?;
    let workflow = workflow_fixture(timed_wait_then_finish_workflow(), "timed_wait_then_finish")
        .map_err(proptest::test_runner::TestCaseError::fail)?;
    let run = super::RunId::new(13);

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
    proptest::prop_assert_eq!(shard.pending_timer_count(), 1);
    proptest::prop_assert_eq!(
        timer_command(&shard, run).map(|command| shard.enqueue(command)),
        Some(Ok(()))
    );
    proptest::prop_assert_eq!(shard.tick(), Ok(true));

    proptest::prop_assert_eq!(shard.pending_timer_count(), 0);
    proptest::prop_assert_eq!(shard.counters().snapshot().runs_completed, 1);
    Ok(())
}

#[test]
fn ask_timeout_cleans_pending_timer_even_with_initialized_answer_slot()
-> proptest::test_runner::TestCaseResult {
    let config = small_config();
    let mut shard = Shard::new(config)?;
    let workflow = workflow_fixture(
        timed_ask_without_answer_workflow(),
        "timed_ask_without_answer",
    )
    .map_err(proptest::test_runner::TestCaseError::fail)?;
    let run = super::RunId::new(14);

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
    proptest::prop_assert_eq!(shard.pending_timer_count(), 1);
    initialize_answer_slot_and_fire(&mut shard, run)?;

    proptest::prop_assert_eq!(shard.pending_timer_count(), 0);
    proptest::prop_assert_eq!(shard.counters().snapshot().runs_failed, 1);
    Ok(())
}

#[cfg(test)]
fn initialize_answer_slot_and_fire(
    shard: &mut Shard,
    run: super::RunId,
) -> proptest::test_runner::TestCaseResult {
    use proptest::test_runner::TestCaseError;

    let state = shard
        .run_state_get_mut(run)
        .ok_or_else(|| TestCaseError::fail("live Ask"))?;
    state
        .frame
        .write_slot(SlotIdx::new(2), SlotValue::I64(73))?;
    let timer = shard
        .timer_entry(run)
        .ok_or_else(|| TestCaseError::fail("Ask timer"))?;
    shard.enqueue(ShardCommand::TimerFired {
        run,
        generation: timer.generation,
        deadline: timer.deadline,
        kind: timer.kind,
    })?;
    let wall_now = crate::shard::helpers::timer::wall_clock_millis_since_epoch();
    crate::shard::helpers::timer::with_test_time(timer.deadline, wall_now, || {
        proptest::prop_assert_eq!(shard.tick(), Ok(true));
        Ok(())
    })
}

#[test]
fn enqueue_returns_queue_full_when_capacity_exceeded() -> proptest::test_runner::TestCaseResult {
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
fn tick_after_shutdown_returns_false() -> proptest::test_runner::TestCaseResult {
    let config = small_config();
    let mut shard = Shard::new(config)?;
    proptest::prop_assert_eq!(shard.enqueue(ShardCommand::Shutdown), Ok(()));
    proptest::prop_assert_eq!(shard.tick(), Ok(false));
    proptest::prop_assert_eq!(shard.tick(), Ok(false));
    Ok(())
}

#[test]
fn submit_returns_run_already_exists_for_duplicate() -> proptest::test_runner::TestCaseResult {
    let config = small_config();
    let mut shard = Shard::new(config)?;
    let workflow = workflow_fixture(suspended_workflow(), "suspended_workflow")
        .map_err(proptest::test_runner::TestCaseError::fail)?;
    let run = super::RunId::new(42);
    proptest::prop_assert_eq!(
        shard.enqueue(ShardCommand::SubmitWithInputsAndContracts {
            run,
            workflow: workflow.clone(),
            caps: test_fixtures::contract_capability_for(ActionId::new(0)),
            action_contracts: test_fixtures::contracts_through(ActionId::new(0)),
            inputs: Box::from([(SlotIdx::ZERO, SlotValue::I64(0))])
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
