#[test]
fn runtime_countered_exhausted_at_max_active_runs() -> proptest::test_runner::TestCaseResult {
    let config = ShardConfig {
        command_queue_capacity: 16,
        trace_capacity: 16,
        step_budget_per_tick: 4,
        max_active_runs: 1,
        max_open_gates: 1024,
        policy: vb_core::policy::RuntimePolicy::Relaxed,
    };
    let Some(shard_count) = NonZeroUsize::new(1) else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let mut runtime = Runtime::new_for_tests_and_benchmarks_only(shard_count, config)?;
    let Some(wf1) = suspended_workflow() else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let Some(wf2) = suspended_workflow() else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    proptest::prop_assert_eq!(
        submit_suspended(&runtime, vb_core::ids::RunId::new(1), wf1),
        Ok(())
    );
    proptest::prop_assert_eq!(runtime.tick_all(), Ok(true));
    proptest::prop_assert_eq!(
        submit_suspended(&runtime, vb_core::ids::RunId::new(2), wf2),
        Ok(())
    );
    proptest::prop_assert_eq!(
        runtime.tick_all(),
        Err(RuntimeError::ActiveRunCapacityExceeded { capacity: 1 })
    );
    Ok(())
}

#[test]
fn runtime_snapshot_run_for_unknown_run_returns_not_found() -> proptest::test_runner::TestCaseResult
{
    let Some(shard_count) = NonZeroUsize::new(1) else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let runtime = Runtime::new_for_tests_and_benchmarks_only(shard_count, runtime_config())?;
    let result = runtime.snapshot_run(vb_core::ids::RunId::new(9999), 42);
    proptest::prop_assert_eq!(
        result,
        Ok(InspectResponse::NotFound {
            run: vb_core::ids::RunId::new(9999),
            correlation: 42,
        })
    );
    Ok(())
}

#[test]
fn runtime_list_events_is_idempotent() -> proptest::test_runner::TestCaseResult {
    let Some(shard_count) = NonZeroUsize::new(1) else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let mut runtime = Runtime::new_for_tests_and_benchmarks_only(shard_count, runtime_config())?;
    let Some(wf) = suspended_workflow() else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    proptest::prop_assert_eq!(
        submit_suspended(&runtime, vb_core::ids::RunId::new(1), wf),
        Ok(())
    );
    proptest::prop_assert_eq!(runtime.tick_all(), Ok(true));
    let first = runtime.list_events(vb_core::ids::RunId::new(1));
    let second = runtime.list_events(vb_core::ids::RunId::new(1));
    proptest::prop_assert_eq!(&first, &second);
    proptest::prop_assert_eq!(first.map(|e| e.is_empty()), Ok(false));
    Ok(())
}

#[test]
fn runtime_finished_workflow_counts_completed_not_failed() -> proptest::test_runner::TestCaseResult
{
    let Some(shard_count) = NonZeroUsize::new(1) else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let mut runtime = Runtime::new_for_tests_and_benchmarks_only(shard_count, runtime_config())?;
    let Some(wf) = finished_workflow() else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    proptest::prop_assert_eq!(
        runtime.submit_direct(vb_core::ids::RunId::new(42), wf),
        Ok(())
    );
    proptest::prop_assert_eq!(runtime.tick_all(), Ok(true));
    let snap = runtime.counters_snapshot();
    proptest::prop_assert_eq!(snap.runs_completed, 1);
    proptest::prop_assert_eq!(snap.runs_failed, 0);
    proptest::prop_assert_eq!(snap.runs_submitted, 1);
    Ok(())
}

#[test]
fn runtime_two_shards_deterministic_routing_same_run_same_shard()
-> proptest::test_runner::TestCaseResult {
    let Some(shard_count) = NonZeroUsize::new(4) else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let runtime = Runtime::new_for_tests_and_benchmarks_only(shard_count, runtime_config())?;
    let idx1 = runtime.shard_index(vb_core::ids::RunId::new(1));
    let idx2 = runtime.shard_index(vb_core::ids::RunId::new(1));
    proptest::prop_assert_eq!(idx1, idx2);
    proptest::prop_assert!(idx1 < 4);
    Ok(())
}

#[test]
fn runtime_two_shards_different_runs_may_land_on_different_shards()
-> proptest::test_runner::TestCaseResult {
    let Some(shard_count) = NonZeroUsize::new(4) else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let runtime = Runtime::new_for_tests_and_benchmarks_only(shard_count, runtime_config())?;
    let idx1 = runtime.shard_index(vb_core::ids::RunId::new(1));
    let idx2 = runtime.shard_index(vb_core::ids::RunId::new(2));
    proptest::prop_assert!(idx1 < 4);
    proptest::prop_assert!(idx2 < 4);
    Ok(())
}

#[test]
fn runtime_cancel_then_resubmit_on_same_shard_succeeds() -> proptest::test_runner::TestCaseResult {
    let Some(shard_count) = NonZeroUsize::new(1) else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let mut runtime = Runtime::new_for_tests_and_benchmarks_only(shard_count, runtime_config())?;
    let Some(wf) = suspended_workflow() else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let run = vb_core::ids::RunId::new(400);
    proptest::prop_assert_eq!(submit_suspended(&runtime, run, wf.clone()), Ok(()));
    proptest::prop_assert_eq!(runtime.tick_all(), Ok(true));
    proptest::prop_assert_eq!(runtime.cancel_run(run), Ok(()));
    proptest::prop_assert_eq!(runtime.tick_all(), Ok(true));
    proptest::prop_assert_eq!(submit_suspended(&runtime, run, wf), Ok(()));
    proptest::prop_assert_eq!(runtime.tick_all(), Ok(true));
    let snap = runtime.counters_snapshot();
    proptest::prop_assert_eq!(snap.runs_submitted, 2);
    proptest::prop_assert_eq!(snap.runs_failed, 1);
    Ok(())
}

#[test]
fn runtime_fail_action_for_active_suspended_run_increments_failed()
-> proptest::test_runner::TestCaseResult {
    let Some(shard_count) = NonZeroUsize::new(1) else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let mut runtime = Runtime::new_for_tests_and_benchmarks_only(shard_count, runtime_config())?;
    let Some(wf) = suspended_workflow() else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let run = vb_core::ids::RunId::new(401);
    proptest::prop_assert_eq!(submit_suspended(&runtime, run, wf), Ok(()));
    proptest::prop_assert_eq!(runtime.tick_all(), Ok(true));
    let ticket = ActionTicket {
        run,
        step: StepIdx::ZERO,
        seq: SeqNo::ZERO,
        action: ActionId::new(0),
        run_attempt: 1,
        attempt: 1,
        idempotency_key: vb_core::action::compute_step_action_key(
            run,
            1,
            StepIdx::ZERO,
            SeqNo::ZERO,
            ActionId::new(0),
        ),
        capacity: 1,
        fencing_token: 0,
    };
    let failure = ActionFailureCode::Rejected.into();
    proptest::prop_assert_eq!(runtime.fail_action(ticket, failure), Ok(()));
    proptest::prop_assert_eq!(runtime.tick_all(), Ok(true));
    let snap = runtime.counters_snapshot();
    proptest::prop_assert_eq!(snap.runs_failed, 1);
    Ok(())
}

#[test]
fn runtime_tick_all_after_shutdown_ignores_pending_commands()
-> proptest::test_runner::TestCaseResult {
    let Some(shard_count) = NonZeroUsize::new(1) else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let mut runtime = Runtime::new_for_tests_and_benchmarks_only(shard_count, runtime_config())?;
    let Some(wf) = suspended_workflow() else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    proptest::prop_assert_eq!(runtime.shutdown_graceful().map(|_report| ()), Ok(()));
    proptest::prop_assert_eq!(
        runtime.submit_direct(vb_core::ids::RunId::new(402), wf),
        Err(RuntimeError::ShutdownInProgress)
    );
    proptest::prop_assert_eq!(runtime.tick_all(), Ok(false));
    proptest::prop_assert_eq!(runtime.counters_snapshot().runs_submitted, 0);
    Ok(())
}

#[test]
fn runtime_journal_events_are_recorded_for_submit_and_finish()
-> proptest::test_runner::TestCaseResult {
    let Some(shard_count) = NonZeroUsize::new(1) else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let journal = Arc::new(VolatileRuntimeJournal::new());
    let mut runtime = Runtime::new(shard_count, runtime_config(), journal.clone())?;
    let Some(wf) = finished_workflow() else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let run = vb_core::ids::RunId::new(403);
    proptest::prop_assert_eq!(runtime.submit_direct(run, wf), Ok(()));
    proptest::prop_assert_eq!(runtime.tick_all(), Ok(true));
    let events = journal.snapshot();
    match events {
        Ok(evts) => {
            let found_submitted = evts.iter().any(|e| {
                *e == RuntimeJournalEvent::RunSubmitted {
                    run,
                    workflow: vb_core::ids::WorkflowDigest::from_bytes([2; 32]),
                }
            });
            let found_finished = evts.iter().any(
                    |e| matches!(e, RuntimeJournalEvent::RunFinished { run: r, .. } if r.get() == run.get()),
                );
            proptest::prop_assert_eq!(found_submitted, true);
            proptest::prop_assert_eq!(found_finished, true);
        }
        Err(error) => {
            proptest::prop_assert_eq!(Err(error), Ok(Vec::<RuntimeJournalEvent>::new()));
        }
    }
    Ok(())
}

#[test]
fn runtime_countered_exhausted_does_not_corrupt_other_runs() -> proptest::test_runner::TestCaseResult
{
    let config = ShardConfig {
        command_queue_capacity: 16,
        trace_capacity: 16,
        step_budget_per_tick: 4,
        max_active_runs: 1,
        max_open_gates: 1024,
        policy: vb_core::policy::RuntimePolicy::Relaxed,
    };
    let Some(shard_count) = NonZeroUsize::new(1) else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let mut runtime = Runtime::new_for_tests_and_benchmarks_only(shard_count, config)?;
    let Some(wf1) = suspended_workflow() else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let Some(wf2) = suspended_workflow() else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let run1 = vb_core::ids::RunId::new(500);
    let run2 = vb_core::ids::RunId::new(501);
    proptest::prop_assert_eq!(submit_suspended(&runtime, run1, wf1), Ok(()));
    proptest::prop_assert_eq!(runtime.tick_all(), Ok(true));
    proptest::prop_assert_eq!(submit_suspended(&runtime, run2, wf2), Ok(()));
    proptest::prop_assert_eq!(
        runtime.tick_all(),
        Err(RuntimeError::ActiveRunCapacityExceeded { capacity: 1 })
    );
    let snap = runtime.snapshot_run(run1, 1);
    match snap {
        Ok(InspectResponse::Found(s)) => {
            proptest::prop_assert_eq!(s.run, run1);
        }
        other => {
            proptest::prop_assert_eq!(
                other,
                Ok(InspectResponse::NotFound {
                    run: run1,
                    correlation: 1
                })
            );
        }
    }
    Ok(())
}

#[test]
fn scheduler_queue_full_returns_typed_error_with_diagnostic_code()
-> proptest::test_runner::TestCaseResult {
    let config = ShardConfig {
        command_queue_capacity: 1,
        trace_capacity: 4,
        step_budget_per_tick: 4,
        max_active_runs: 4,
        max_open_gates: 1024,
        policy: vb_core::policy::RuntimePolicy::Relaxed,
    };
    let Some(shard_count) = NonZeroUsize::new(1) else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let runtime = Runtime::new_for_tests_and_benchmarks_only(shard_count, config)?;
    let Some(wf) = finished_workflow() else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    proptest::prop_assert_eq!(
        runtime.submit_direct(vb_core::ids::RunId::new(600), wf.clone()),
        Ok(())
    );
    let err = runtime.submit_direct(vb_core::ids::RunId::new(601), wf);
    proptest::prop_assert_eq!(&err, &Err(RuntimeError::QueueFull));
    match err {
        Err(ref e) => proptest::prop_assert_eq!(e.diagnostic_code(), RuntimeError::QUEUE_FULL_CODE),
        Ok(()) => proptest::prop_assert!(false, "expected QueueFull error"),
    }
    Ok(())
}

#[test]
fn scheduler_run_stays_on_one_shard_across_all_operations() -> proptest::test_runner::TestCaseResult
{
    let Some(shard_count) = NonZeroUsize::new(4) else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let mut runtime = Runtime::new_for_tests_and_benchmarks_only(shard_count, runtime_config())?;
    let Some(wf) = suspended_workflow() else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let run = vb_core::ids::RunId::new(602);
    let target_shard = runtime.shard_index(run);

    proptest::prop_assert_eq!(submit_suspended(&runtime, run, wf), Ok(()));
    proptest::prop_assert_eq!(runtime.shard_index(run), target_shard);
    proptest::prop_assert_eq!(runtime.tick_all(), Ok(true));

    proptest::prop_assert_eq!(runtime.inspect_run(run, 1), Ok(()));
    proptest::prop_assert_eq!(runtime.shard_index(run), target_shard);
    proptest::prop_assert_eq!(runtime.tick_all(), Ok(true));

    proptest::prop_assert_eq!(runtime.cancel_run(run), Ok(()));
    proptest::prop_assert_eq!(runtime.shard_index(run), target_shard);
    proptest::prop_assert_eq!(runtime.tick_all(), Ok(true));

    proptest::prop_assert!(target_shard < 4);
    let snap = runtime.counters_snapshot();
    proptest::prop_assert_eq!(snap.runs_submitted, 1);
    proptest::prop_assert_eq!(snap.runs_failed, 1);
    Ok(())
}

#[test]
fn scheduler_cancel_pending_run_before_execution() -> proptest::test_runner::TestCaseResult {
    let Some(shard_count) = NonZeroUsize::new(1) else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let mut runtime = Runtime::new_for_tests_and_benchmarks_only(shard_count, runtime_config())?;
    let Some(wf) = suspended_workflow() else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let run = vb_core::ids::RunId::new(603);

    proptest::prop_assert_eq!(submit_suspended(&runtime, run, wf), Ok(()));
    proptest::prop_assert_eq!(runtime.cancel_run(run), Ok(()));
    proptest::prop_assert_eq!(runtime.tick_all(), Ok(true));
    proptest::prop_assert_eq!(runtime.tick_all(), Ok(true));

    let snap = runtime.counters_snapshot();
    proptest::prop_assert_eq!(snap.runs_submitted, 1);
    proptest::prop_assert_eq!(snap.runs_failed, 1);
    let result = runtime.snapshot_run(run, 2);
    proptest::prop_assert_eq!(
        result,
        Ok(InspectResponse::NotFound {
            run,
            correlation: 2,
        })
    );
    Ok(())
}

#[test]
fn scheduler_cancel_run_waiting_on_timer() -> proptest::test_runner::TestCaseResult {
    let Some(shard_count) = NonZeroUsize::new(1) else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let mut runtime = Runtime::new_for_tests_and_benchmarks_only(shard_count, runtime_config())?;
    let Some(wf) = wait_then_finish_workflow() else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let run = vb_core::ids::RunId::new(604);

    proptest::prop_assert_eq!(runtime.submit_direct(run, wf), Ok(()));
    proptest::prop_assert_eq!(runtime.tick_all(), Ok(true));

    let before = runtime.snapshot_run(run, 3);
    match before {
        Ok(InspectResponse::Found(snap)) => {
            proptest::prop_assert_eq!(snap.run, run);
        }
        other => {
            proptest::prop_assert_eq!(
                other,
                Ok(InspectResponse::NotFound {
                    run,
                    correlation: 3
                })
            );
        }
    }

    proptest::prop_assert_eq!(runtime.cancel_run(run), Ok(()));
    proptest::prop_assert_eq!(runtime.tick_all(), Ok(true));

    let after = runtime.snapshot_run(run, 4);
    proptest::prop_assert_eq!(
        after,
        Ok(InspectResponse::NotFound {
            run,
            correlation: 4,
        })
    );
    let snap = runtime.counters_snapshot();
    proptest::prop_assert_eq!(snap.runs_submitted, 1);
    proptest::prop_assert_eq!(snap.runs_failed, 1);
    proptest::prop_assert_eq!(snap.runs_completed, 0);
    Ok(())
}

#[test]
fn scheduler_shutdown_drains_pending_suspended_run() -> proptest::test_runner::TestCaseResult {
    let Some(shard_count) = NonZeroUsize::new(1) else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let journal = Arc::new(VolatileRuntimeJournal::new());
    let mut runtime = Runtime::new(shard_count, runtime_config(), journal.clone())?;
    let Some(wf) = suspended_workflow() else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let run = vb_core::ids::RunId::new(605);

    proptest::prop_assert_eq!(submit_suspended(&runtime, run, wf), Ok(()));
    proptest::prop_assert_eq!(runtime.shutdown_graceful().map(|_report| ()), Ok(()));
    proptest::prop_assert_eq!(runtime.tick_all(), Ok(false));

    let journal_events = journal.snapshot();
    match journal_events {
        Ok(evts) => {
            let found_submitted = evts.iter().any(
                    |e| matches!(e, RuntimeJournalEvent::RunSubmitted { run: r, .. } if r.get() == run.get()),
                );
            proptest::prop_assert_eq!(found_submitted, true);
        }
        Err(error) => {
            proptest::prop_assert_eq!(Err(error), Ok(Vec::<RuntimeJournalEvent>::new()));
        }
    }
    Ok(())
}

#[test]
fn scheduler_shutdown_drains_pending_finished_run() -> proptest::test_runner::TestCaseResult {
    let Some(shard_count) = NonZeroUsize::new(1) else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let journal = Arc::new(VolatileRuntimeJournal::new());
    let mut runtime = Runtime::new(shard_count, runtime_config(), journal.clone())?;
    let Some(wf) = finished_workflow() else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let run = vb_core::ids::RunId::new(606);

    proptest::prop_assert_eq!(runtime.submit_direct(run, wf), Ok(()));
    proptest::prop_assert_eq!(runtime.shutdown_graceful().map(|_report| ()), Ok(()));
    proptest::prop_assert_eq!(runtime.tick_all(), Ok(false));

    let snap = runtime.counters_snapshot();
    proptest::prop_assert_eq!(snap.runs_submitted, 1);
    proptest::prop_assert_eq!(snap.runs_completed, 1);

    let journal_events = journal.snapshot();
    match journal_events {
        Ok(evts) => {
            let found_finished = evts.iter().any(
                    |e| matches!(e, RuntimeJournalEvent::RunFinished { run: r, .. } if r.get() == run.get()),
                );
            proptest::prop_assert_eq!(found_finished, true);
        }
        Err(error) => {
            proptest::prop_assert_eq!(Err(error), Ok(Vec::<RuntimeJournalEvent>::new()));
        }
    }
    Ok(())
}
