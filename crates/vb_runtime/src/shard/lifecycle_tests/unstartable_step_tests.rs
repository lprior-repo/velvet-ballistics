fn three_step_workflow()
-> Result<vb_core::workflow::CompiledWorkflow, proptest::test_runner::TestCaseError> {
    let step = |id: u16| {
        vb_core::workflow::node(
            StepIdx::new(id),
            CompiledNodeKind::SetConst {
                value: ConstIdx::new(0),
            },
            Some(SlotIdx::ZERO),
            Some(StepIdx::new(id.saturating_add(1))),
        )
    };
    let finish = vb_core::workflow::node(
        StepIdx::new(3),
        CompiledNodeKind::Finish {
            result: SlotIdx::ZERO,
        },
        None,
        None,
    );
    vb_core::workflow::CompiledWorkflow::try_from_parts(WorkflowParts {
        semantic_source_identity: None,
        source_metadata: None,
        name: Box::from("three_steps"),
        digest: WorkflowDigest::from_bytes([9; 32]),
        nodes: Box::from([step(0), step(1), step(2), finish]),
        expressions: Box::from([]),
        accessors: Box::from([]),
        constants: Box::from([ConstValue::I64(10)]),
        slot_count: 1,
        symbols_count: 0,
        entry: StepIdx::ZERO,
        step_names: Box::from([]),
        resource_contract: ResourceContract::DEFAULT,
        input_slots: Box::from([]),
    })
    .map_err(|error| proptest::test_runner::TestCaseError::fail(error.to_string()))
}

#[test]
fn a_run_that_stands_on_a_step_no_tick_can_start_fails_with_a_journal_row()
-> proptest::test_runner::TestCaseResult {
    let run = RunId::new(84_300);
    let journal = std::sync::Arc::new(crate::journal::VolatileRuntimeJournal::new());
    let shared: SharedRuntimeJournal = journal.clone();
    let mut shard = Shard::new_with_journal(
        ShardConfig {
            step_budget_per_tick: 1,
            ..small_config()
        },
        shared,
    )?;
    shard.enqueue(ShardCommand::SubmitWithContracts {
        run,
        workflow: three_step_workflow()?,
        caps: CapabilitySet::empty(),
        action_contracts: Box::new([]),
    })?;
    proptest::prop_assert_eq!(shard.tick(), Ok(true));
    let state = shard
        .run_state_get_mut(run)
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("live run"))?;
    proptest::prop_assert_eq!(state.frame.pc(), StepIdx::new(1));
    state.frame.mark_failed(StepIdx::new(2))?;
    for _ in 0..4 {
        proptest::prop_assert_eq!(shard.tick(), Ok(true));
    }
    let events = journal.snapshot()?;
    proptest::prop_assert_eq!(
        resume_suspended_count_run_events(&events, run, resume_suspended_is_run_failed),
        1
    );
    proptest::prop_assert!(!shard.run_state_contains(run));
    proptest::prop_assert_eq!(shard.counters().snapshot().runs_failed, 1);
    Ok(())
}
