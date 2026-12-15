#[test]
fn snapshot_run_returns_not_found_for_missing_run() -> proptest::test_runner::TestCaseResult {
    let shard = Shard::new(small_config())?;
    let response = shard.snapshot_run(RunId::new(999), 42);
    match response {
        super::InspectResponse::NotFound { run, correlation } => {
            proptest::prop_assert_eq!(run, RunId::new(999));
            proptest::prop_assert_eq!(correlation, 42);
        }
        other => {
            proptest::prop_assert_eq!(
                other,
                super::InspectResponse::NotFound {
                    run: RunId::new(999),
                    correlation: 42,
                }
            );
        }
    }
    Ok(())
}

fn submit_finished_run(shard: &mut Shard, run: RunId) {
    let Some(wf) = finished_workflow() else {
        assert_eq!(None::<()>, Some(()));
        return;
    };
    assert_eq!(
        shard.enqueue(ShardCommand::Submit {
            run,
            workflow: wf,
            caps: CapabilitySet::empty(),
        }),
        Ok(())
    );
    assert_eq!(shard.tick(), Ok(true));
}

#[test]
fn frame_pool_metrics_zero_initially() -> proptest::test_runner::TestCaseResult {
    let shard = Shard::new(small_config())?;
    let (free, total) = shard.frame_pool_metrics();
    proptest::prop_assert_eq!(free, 0);
    proptest::prop_assert_eq!(total, 0);
    Ok(())
}

#[test]
fn shard_with_run_id_zero() -> proptest::test_runner::TestCaseResult {
    let mut shard = Shard::new(small_config())?;
    let Some(wf) = finished_workflow() else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    proptest::prop_assert_eq!(
        shard.enqueue(ShardCommand::Submit {
            run: RunId::new(0),
            workflow: wf,
            caps: CapabilitySet::empty(),
        }),
        Ok(())
    );
    proptest::prop_assert_eq!(shard.tick(), Ok(true));
    proptest::prop_assert_eq!(shard.counters().snapshot().runs_completed, 1);
    Ok(())
}

#[test]
fn shard_with_max_run_id() -> proptest::test_runner::TestCaseResult {
    let mut shard = Shard::new(small_config())?;
    let Some(wf) = finished_workflow() else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    proptest::prop_assert_eq!(
        shard.enqueue(ShardCommand::Submit {
            run: RunId::new(u64::MAX),
            workflow: wf,
            caps: CapabilitySet::empty(),
        }),
        Ok(())
    );
    proptest::prop_assert_eq!(shard.tick(), Ok(true));
    proptest::prop_assert_eq!(shard.counters().snapshot().runs_completed, 1);
    Ok(())
}

#[test]
fn shard_handles_multiple_sequential_finished_runs() -> proptest::test_runner::TestCaseResult {
    let mut shard = Shard::new(small_config())?;
    submit_finished_run(&mut shard, RunId::new(0));
    submit_finished_run(&mut shard, RunId::new(1));
    submit_finished_run(&mut shard, RunId::new(2));
    submit_finished_run(&mut shard, RunId::new(3));
    proptest::prop_assert_eq!(shard.counters().snapshot().runs_completed, 4);
    proptest::prop_assert_eq!(shard.counters().snapshot().runs_submitted, 4);
    Ok(())
}

#[test]
fn shard_with_run_id_zero_volatile_journal() -> proptest::test_runner::TestCaseResult {
    let journal = crate::journal::VolatileRuntimeJournal::new();
    let shared: crate::journal::SharedRuntimeJournal = std::sync::Arc::new(journal);
    let mut shard = Shard::new_with_journal(small_config(), shared)?;
    let wf = finished_workflow().ok_or_else(|| {
        proptest::test_runner::TestCaseError::fail("volatile zero-run workflow fixture failed")
    })?;
    proptest::prop_assert_eq!(
        shard.enqueue(ShardCommand::Submit {
            run: RunId::new(0),
            workflow: wf,
            caps: CapabilitySet::empty(),
        }),
        Ok(())
    );
    proptest::prop_assert_eq!(shard.tick(), Ok(true));
    proptest::prop_assert_eq!(shard.counters().snapshot().runs_completed, 1);
    Ok(())
}

#[test]
fn take_inspect_response_returns_none_when_none_pending() -> proptest::test_runner::TestCaseResult {
    let mut shard = Shard::new(small_config())?;
    proptest::prop_assert_eq!(shard.take_inspect_response(), None);
    Ok(())
}

#[test]
fn status_reports_shard_health_and_capacity_without_mutation()
-> proptest::test_runner::TestCaseResult {
    let shard = Shard::new(small_config())?;
    proptest::prop_assert_eq!(shard.enqueue(ShardCommand::Shutdown), Ok(()));
    let before_len = shard.command_queue_len();

    let status = shard.status();

    proptest::prop_assert_eq!(status.health, ShardHealth::Running);
    proptest::prop_assert_eq!(status.running, true);
    proptest::prop_assert_eq!(status.shutting_down, false);
    proptest::prop_assert_eq!(status.command_queue_depth, 1);
    proptest::prop_assert_eq!(status.command_queue_capacity, 16);
    proptest::prop_assert_eq!(status.active_runs, 0);
    proptest::prop_assert_eq!(status.max_active_runs, 4);
    proptest::prop_assert_eq!(status.trace_capacity, 16);
    proptest::prop_assert_eq!(status.trace_dropped, 0);
    proptest::prop_assert_eq!(status.step_budget_per_tick, 4);
    proptest::prop_assert_eq!(
        status.runtime_policy,
        vb_core::policy::RuntimePolicy::Relaxed
    );
    proptest::prop_assert_eq!(shard.command_queue_len(), before_len);
    Ok(())
}

#[test]
fn status_reports_shutting_down_after_shutdown_tick() -> proptest::test_runner::TestCaseResult {
    let mut shard = Shard::new(small_config())?;
    proptest::prop_assert_eq!(shard.enqueue(ShardCommand::Shutdown), Ok(()));
    proptest::prop_assert_eq!(shard.tick(), Ok(false));

    let status = shard.status();

    proptest::prop_assert_eq!(status.health, ShardHealth::ShuttingDown);
    proptest::prop_assert_eq!(status.running, false);
    proptest::prop_assert_eq!(status.shutting_down, true);
    Ok(())
}
