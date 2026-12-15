#[test]
fn review_duplicate_submit_cannot_raise_active_run_queue_cap()
-> proptest::test_runner::TestCaseResult {
    let shard_count = NonZeroUsize::new(1)
        .ok_or_else(|| String::from("one shard"))
        .map_err(proptest::test_runner::TestCaseError::fail)?;
    let workflow = suspended_workflow()
        .ok_or_else(|| String::from("workflow"))
        .map_err(proptest::test_runner::TestCaseError::fail)?;
    let mut parts = workflow.to_parts();
    parts.resource_contract.max_queue_depth = 1;
    let limited = vb_core::CompiledWorkflow::try_from_parts(parts)?;
    let mut runtime = Runtime::new(
        shard_count,
        runtime_config(),
        Arc::new(VolatileRuntimeJournal::new()),
    )?;
    let run = RunId::new(950);
    let tenant = vb_core::ids::TenantId::new(950);
    submit_suspended_tenant(&runtime, run, limited, tenant)?;
    proptest::prop_assert_eq!(runtime.tick_all(), Ok(true));
    proptest::prop_assert_eq!(
        runtime.pending_boundary_snapshot(8).command_queue_depth(),
        0
    );
    let ticket = runtime
        .lookup_pending_action_ticket(run, 0)
        .ok_or_else(|| {
            proptest::test_runner::TestCaseError::fail("missing suspended action ticket")
        })?;
    proptest::prop_assert_eq!(ticket.run, run);
    proptest::prop_assert_eq!(ticket.step, vb_core::ids::StepIdx::ZERO);
    proptest::prop_assert_eq!(ticket.action, vb_core::ids::ActionId::new(0));
    submit_suspended_tenant(&runtime, run, workflow.clone(), tenant)?;
    proptest::prop_assert_eq!(
        runtime.pending_boundary_snapshot(8).command_queue_depth(),
        1
    );
    proptest::prop_assert_eq!(
        submit_suspended_tenant(&runtime, run, workflow, tenant),
        Err(RuntimeError::PerRunQueueDepthExceeded {
            run,
            pending: 1,
            limit: 1
        }),
    );
    proptest::prop_assert_eq!(
        runtime.pending_boundary_snapshot(8).command_queue_depth(),
        1
    );
    Ok(())
}
