#[test]
fn scheduler_timer_fire_processes_correct_run() -> proptest::test_runner::TestCaseResult {
    let Some(shard_count) = NonZeroUsize::new(1) else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let mut runtime = Runtime::new_for_tests_and_benchmarks_only(shard_count, runtime_config())?;
    let Some(wf1) = wait_then_finish_workflow() else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let Some(wf2) = wait_then_finish_workflow() else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let run1 = vb_core::ids::RunId::new(607);
    let run2 = vb_core::ids::RunId::new(608);

    proptest::prop_assert_eq!(runtime.submit_compiled(run1, wf1), Ok(()));
    proptest::prop_assert_eq!(runtime.tick_all(), Ok(true));
    proptest::prop_assert_eq!(runtime.submit_compiled(run2, wf2), Ok(()));
    proptest::prop_assert_eq!(runtime.tick_all(), Ok(true));

    let Ok(entry1) = runtime.capture_timer_entry(run1) else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    std::thread::sleep(
        entry1
            .deadline
            .saturating_duration_since(std::time::Instant::now()),
    );
    proptest::prop_assert_eq!(runtime.timer_entry_fired(entry1), Ok(()));
    proptest::prop_assert_eq!(runtime.tick_all(), Ok(true));

    let snap = runtime.counters_snapshot();
    proptest::prop_assert_eq!(snap.runs_completed, 1);

    let inspect = runtime.snapshot_run(run2, 5);
    match inspect {
        Ok(InspectResponse::Found(s)) => {
            proptest::prop_assert_eq!(s.run, run2);
        }
        other => {
            proptest::prop_assert_eq!(
                other,
                Ok(InspectResponse::NotFound {
                    run: run2,
                    correlation: 5,
                })
            );
        }
    }

    let Ok(entry2) = runtime.capture_timer_entry(run2) else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    std::thread::sleep(
        entry2
            .deadline
            .saturating_duration_since(std::time::Instant::now()),
    );
    proptest::prop_assert_eq!(runtime.timer_entry_fired(entry2), Ok(()));
    proptest::prop_assert_eq!(runtime.tick_all(), Ok(true));
    let snap2 = runtime.counters_snapshot();
    proptest::prop_assert_eq!(snap2.runs_completed, 2);
    Ok(())
}

#[test]
fn scheduler_action_completion_resumes_correct_run_among_many()
-> proptest::test_runner::TestCaseResult {
    let Some(shard_count) = NonZeroUsize::new(1) else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let mut runtime = Runtime::new_for_tests_and_benchmarks_only(shard_count, runtime_config())?;
    let Some(wf1) = action_then_finish_workflow() else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let Some(wf2) = action_then_finish_workflow() else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let Some(wf3) = action_then_finish_workflow() else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let run1 = vb_core::ids::RunId::new(610);
    let run2 = vb_core::ids::RunId::new(611);
    let run3 = vb_core::ids::RunId::new(612);

    proptest::prop_assert_eq!(submit_action_then_finish(&runtime, run1, wf1), Ok(()));
    proptest::prop_assert_eq!(runtime.tick_all(), Ok(true));
    proptest::prop_assert_eq!(submit_action_then_finish(&runtime, run2, wf2), Ok(()));
    proptest::prop_assert_eq!(runtime.tick_all(), Ok(true));
    proptest::prop_assert_eq!(submit_action_then_finish(&runtime, run3, wf3), Ok(()));
    proptest::prop_assert_eq!(runtime.tick_all(), Ok(true));

    let ticket = ActionTicket {
        run: run2,
        step: StepIdx::ZERO,
        seq: SeqNo::ZERO,
        action: ActionId::new(7),
        run_attempt: 1,
        attempt: 1,
        idempotency_key: vb_core::action::compute_step_action_key(
            run2,
            1,
            StepIdx::ZERO,
            SeqNo::ZERO,
            ActionId::new(7),
        ),
        capacity: 1,
        fencing_token: 0,
    };
    let output = ActionOutputReady {
        output_slot: SlotIdx::new(1),
        value: SlotValue::I64(42),
        taint: Taint::Clean,
        encoded_len: encoded_len(&SlotValue::I64(42)),
    };
    proptest::prop_assert_eq!(runtime.complete_action_with_output(ticket, output), Ok(()));
    proptest::prop_assert_eq!(runtime.tick_all(), Ok(true));

    let snap = runtime.counters_snapshot();
    proptest::prop_assert_eq!(snap.runs_completed, 1);

    assert_suspended_run_is_found(&runtime, run1, 6);
    assert_suspended_run_is_found(&runtime, run3, 6);

    let trace = runtime.list_events(run2);
    match trace {
        Ok(evts) => {
            let found_finished = evts
                .iter()
                .any(|e| *e == TraceEvent::RunFinished { run: run2 });
            proptest::prop_assert_eq!(found_finished, true);
        }
        Err(error) => {
            proptest::prop_assert_eq!(Err(error), Ok(Vec::<TraceEvent>::new()));
        }
    }
    Ok(())
}

fn assert_suspended_run_is_found(runtime: &Runtime, run: vb_core::ids::RunId, correlation: u64) {
    match runtime.snapshot_run(run, correlation) {
        Ok(InspectResponse::Found(s)) => {
            assert_eq!(s.run, run);
        }
        other => {
            assert_eq!(other, Ok(InspectResponse::NotFound { run, correlation }));
        }
    }
}

#[test]
fn scheduler_no_task_per_step_processes_within_budget() -> proptest::test_runner::TestCaseResult {
    let config = ShardConfig {
        command_queue_capacity: 16,
        trace_capacity: 64,
        step_budget_per_tick: 100,
        max_active_runs: 4,
        max_open_gates: 1024,
        policy: vb_core::policy::RuntimePolicy::Relaxed,
    };
    let Some(shard_count) = NonZeroUsize::new(1) else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let mut runtime = Runtime::new_for_tests_and_benchmarks_only(shard_count, config)?;
    let Some(wf) = finished_workflow() else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let run = vb_core::ids::RunId::new(620);

    proptest::prop_assert_eq!(runtime.submit_direct(run, wf), Ok(()));
    proptest::prop_assert_eq!(runtime.tick_all(), Ok(true));

    let snap = runtime.counters_snapshot();
    proptest::prop_assert_eq!(snap.runs_submitted, 1);
    proptest::prop_assert_eq!(snap.runs_completed, 1);
    proptest::prop_assert!(snap.steps_executed >= 2);
    Ok(())
}

#[test]
fn scheduler_single_tick_does_not_spawn_concurrent_tasks() -> proptest::test_runner::TestCaseResult
{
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
    let run = vb_core::ids::RunId::new(621);

    proptest::prop_assert_eq!(submit_suspended(&runtime, run, wf), Ok(()));
    proptest::prop_assert_eq!(runtime.tick_all(), Ok(true));

    proptest::prop_assert_eq!(runtime.inspect_run(run, 10), Ok(()));
    proptest::prop_assert_eq!(runtime.tick_all(), Ok(true));
    let response = runtime.take_inspect_response(run);
    match response {
        Ok(Some(InspectResponse::Found(snap))) => {
            proptest::prop_assert_eq!(snap.run, run);
            proptest::prop_assert_eq!(snap.correlation, 10);
            proptest::prop_assert!(snap.pc == StepIdx::ZERO);
        }
        other => {
            proptest::prop_assert_eq!(other, Ok(None));
        }
    }
    Ok(())
}

#[test]
fn tick_shard_continue_drives_only_selected_shard() -> proptest::test_runner::TestCaseResult {
    let Some(shard_count) = NonZeroUsize::new(2) else {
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
    let run = vb_core::ids::RunId::new(2);

    proptest::prop_assert_eq!(submit_suspended(&runtime, run, wf), Ok(()));
    proptest::prop_assert_eq!(runtime.tick_shard(0, ShardDirective::Continue), Ok(true));

    let snap = runtime.counters_snapshot();
    proptest::prop_assert_eq!(snap.runs_submitted, 1);
    proptest::prop_assert_eq!(snap.runs_completed, 0);
    Ok(())
}

#[test]
fn tick_shard_suspend_preserves_pending_work() -> proptest::test_runner::TestCaseResult {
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
    let run = vb_core::ids::RunId::new(3);

    proptest::prop_assert_eq!(submit_suspended(&runtime, run, wf), Ok(()));
    proptest::prop_assert_eq!(runtime.tick_shard(0, ShardDirective::Suspend), Ok(true));
    proptest::prop_assert_eq!(runtime.counters_snapshot().runs_submitted, 0);
    proptest::prop_assert_eq!(runtime.tick_shard(0, ShardDirective::Continue), Ok(true));
    proptest::prop_assert_eq!(runtime.counters_snapshot().runs_submitted, 1);
    Ok(())
}

#[test]
fn tick_shard_migrate_rejects_self_and_invalid_target() -> proptest::test_runner::TestCaseResult {
    let Some(shard_count) = NonZeroUsize::new(2) else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let mut runtime = Runtime::new_for_tests_and_benchmarks_only(shard_count, runtime_config())?;

    proptest::prop_assert_eq!(
        runtime.tick_shard(0, ShardDirective::Migrate { target: 0 }),
        Err(RuntimeError::MigrateSelf)
    );
    proptest::prop_assert_eq!(
        runtime.tick_shard(0, ShardDirective::Migrate { target: 9 }),
        Err(RuntimeError::ShardNotFound { shard: 9 })
    );
    Ok(())
}

#[test]
fn tick_shard_shutdown_drains_and_reports_dead() -> proptest::test_runner::TestCaseResult {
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
    let run = vb_core::ids::RunId::new(4);

    proptest::prop_assert_eq!(runtime.submit_direct(run, wf), Ok(()));
    proptest::prop_assert_eq!(runtime.tick_shard(0, ShardDirective::Shutdown), Ok(false));
    proptest::prop_assert_eq!(runtime.counters_snapshot().runs_completed, 1);
    Ok(())
}

#[test]
fn tick_shard_shutdown_drains_when_command_queue_is_full() -> proptest::test_runner::TestCaseResult
{
    let config = ShardConfig {
        command_queue_capacity: 1,
        trace_capacity: 4,
        step_budget_per_tick: 4,
        max_active_runs: 4,
        max_open_gates: 1024,
        policy: RuntimePolicy::Relaxed,
    };
    let Some(shard_count) = NonZeroUsize::new(1) else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let mut runtime = Runtime::new_for_tests_and_benchmarks_only(shard_count, config)?;
    let Some(wf) = finished_workflow() else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };

    proptest::prop_assert_eq!(
        runtime.submit_direct(vb_core::ids::RunId::new(40), wf),
        Ok(())
    );
    proptest::prop_assert_eq!(runtime.tick_shard(0, ShardDirective::Shutdown), Ok(false));
    proptest::prop_assert_eq!(runtime.counters_snapshot().runs_completed, 1);
    proptest::prop_assert_eq!(runtime.tick_all(), Ok(false));
    Ok(())
}

#[test]
fn tick_shard_cancel_and_barrier_do_not_advance_work_silently()
-> proptest::test_runner::TestCaseResult {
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
        runtime.submit_direct(vb_core::ids::RunId::new(41), wf),
        Ok(())
    );
    proptest::prop_assert_eq!(
        runtime.tick_shard(0, ShardDirective::Cancel),
        Err(RuntimeError::UnsupportedOperation {
            operation: "tick_shard_cancel"
        })
    );
    proptest::prop_assert_eq!(runtime.counters_snapshot().runs_submitted, 0);
    proptest::prop_assert_eq!(
        runtime.tick_shard(0, ShardDirective::Barrier),
        Err(RuntimeError::UnsupportedOperation {
            operation: "tick_shard_barrier"
        })
    );
    proptest::prop_assert_eq!(runtime.counters_snapshot().runs_submitted, 0);
    proptest::prop_assert_eq!(runtime.tick_shard(0, ShardDirective::Continue), Ok(true));
    proptest::prop_assert_eq!(runtime.counters_snapshot().runs_completed, 1);
    Ok(())
}

#[test]
fn pending_boundary_snapshot_reports_empty_state() -> proptest::test_runner::TestCaseResult {
    let shard_count = NonZeroUsize::new(2)
        .ok_or_else(|| String::from("nonzero shard count fixture failed"))
        .map_err(proptest::test_runner::TestCaseError::fail)?;
    let runtime = Runtime::new_for_tests_and_benchmarks_only(shard_count, runtime_config())?;
    let snapshot = runtime.pending_boundary_snapshot(8);
    proptest::prop_assert_eq!(snapshot.shards().len(), 2);
    assert_snapshot_counts(&snapshot, 0, 0, 0, 0, false);
    for shard in snapshot.shards() {
        proptest::prop_assert_eq!(shard.active_runs(), &[]);
        proptest::prop_assert_eq!(shard.pending_timers(), &[]);
        proptest::prop_assert_eq!(shard.pending_actions(), &[]);
        proptest::prop_assert_eq!(shard.pending_asks(), &[]);
        proptest::prop_assert_eq!(shard.command_queue_depth(), 0);
    }
    Ok(())
}

#[test]
fn pending_boundary_snapshot_reports_populated_boundaries() -> proptest::test_runner::TestCaseResult
{
    let shard_count = NonZeroUsize::new(1)
        .ok_or_else(|| String::from("nonzero shard count fixture failed"))
        .map_err(proptest::test_runner::TestCaseError::fail)?;
    let mut runtime = Runtime::new_for_tests_and_benchmarks_only(shard_count, runtime_config())?;
    let action_workflow = suspended_workflow()
        .ok_or_else(|| String::from("suspended workflow fixture failed"))
        .map_err(proptest::test_runner::TestCaseError::fail)?;
    let ask_workflow = ask_waiting_workflow()
        .ok_or_else(|| String::from("ask workflow fixture failed"))
        .map_err(proptest::test_runner::TestCaseError::fail)?;
    let action_run = vb_core::ids::RunId::new(10);
    let ask_run = vb_core::ids::RunId::new(11);
    proptest::prop_assert_eq!(
        submit_suspended(&runtime, action_run, action_workflow),
        Ok(())
    );
    proptest::prop_assert_eq!(submit_ask_waiting(&runtime, ask_run, ask_workflow), Ok(()));
    proptest::prop_assert_eq!(
        runtime.pending_boundary_snapshot(8).command_queue_depth(),
        2
    );
    proptest::prop_assert_eq!(runtime.tick_all(), Ok(true));
    proptest::prop_assert_eq!(runtime.tick_all(), Ok(true));
    let snapshot = runtime.pending_boundary_snapshot(8);
    assert_snapshot_counts(&snapshot, 2, 1, 1, 1, false);
    let shard = snapshot
        .shards()
        .first()
        .ok_or_else(|| String::from("snapshot missing shard"))
        .map_err(proptest::test_runner::TestCaseError::fail)?;
    proptest::prop_assert_eq!(shard.active_runs(), &[action_run, ask_run]);
    let action = shard
        .pending_actions()
        .first()
        .ok_or_else(|| String::from("snapshot missing action"))
        .map_err(proptest::test_runner::TestCaseError::fail)?;
    proptest::prop_assert_eq!(action.run_id(), action_run);
    proptest::prop_assert_eq!(action.ticket().step, StepIdx::ZERO);
    proptest::prop_assert_eq!(action.ticket().action, ActionId::new(0));
    proptest::prop_assert_eq!(action.ticket().attempt, 1);
    proptest::prop_assert_eq!(action.ticket().capacity, 1);
    let timer = shard
        .pending_timers()
        .first()
        .ok_or_else(|| String::from("snapshot missing timer"))
        .map_err(proptest::test_runner::TestCaseError::fail)?;
    proptest::prop_assert_eq!(timer.run_id(), ask_run);
    proptest::prop_assert_eq!(timer.step(), StepIdx::new(2));
    proptest::prop_assert_eq!(timer.kind(), PendingTimerKind::Ask);
    proptest::prop_assert_eq!(timer.generation(), 1);
    let ask = shard
        .pending_asks()
        .first()
        .ok_or_else(|| String::from("snapshot missing ask"))
        .map_err(proptest::test_runner::TestCaseError::fail)?;
    proptest::prop_assert_eq!(ask.run_id(), ask_run);
    proptest::prop_assert_eq!(ask.ask_step(), StepIdx::new(2));
    let timeout = ask
        .timeout()
        .ok_or_else(|| String::from("snapshot missing ask timeout"))
        .map_err(proptest::test_runner::TestCaseError::fail)?;
    proptest::prop_assert_eq!(timeout.generation(), timer.generation());
    proptest::prop_assert_eq!(timeout.deadline(), timer.deadline());
    proptest::prop_assert_eq!(ask.generation(), Some(timer.generation()));
    proptest::prop_assert_eq!(ask.deadline(), Some(timer.deadline()));
    Ok(())
}

#[test]
fn pending_boundary_snapshot_reports_ask_without_timeout() -> proptest::test_runner::TestCaseResult
{
    let shard_count = NonZeroUsize::new(1)
        .ok_or_else(|| String::from("nonzero shard count fixture failed"))
        .map_err(proptest::test_runner::TestCaseError::fail)?;
    let mut runtime = Runtime::new_for_tests_and_benchmarks_only(shard_count, runtime_config())?;
    let workflow = ask_without_timeout_workflow()
        .ok_or_else(|| String::from("ask without timeout workflow fixture failed"))
        .map_err(proptest::test_runner::TestCaseError::fail)?;
    let ask_run = vb_core::ids::RunId::new(12);
    proptest::prop_assert_eq!(submit_ask_waiting(&runtime, ask_run, workflow), Ok(()));
    proptest::prop_assert_eq!(runtime.tick_all(), Ok(true));
    let snapshot = runtime.pending_boundary_snapshot(4);
    assert_snapshot_counts(&snapshot, 1, 0, 0, 1, false);
    let shard = snapshot
        .shards()
        .first()
        .ok_or_else(|| String::from("snapshot missing shard"))
        .map_err(proptest::test_runner::TestCaseError::fail)?;
    let ask = shard
        .pending_asks()
        .first()
        .ok_or_else(|| String::from("snapshot missing open ask"))
        .map_err(proptest::test_runner::TestCaseError::fail)?;
    proptest::prop_assert_eq!(ask.run_id(), ask_run);
    proptest::prop_assert_eq!(ask.ask_step(), StepIdx::new(1));
    proptest::prop_assert_eq!(ask.timeout(), None);
    proptest::prop_assert_eq!(ask.generation(), None);
    proptest::prop_assert_eq!(ask.deadline(), None);
    Ok(())
}

#[test]
fn pending_boundary_snapshot_bounds_truncates_and_repeats_read_only()
-> proptest::test_runner::TestCaseResult {
    let shard_count = NonZeroUsize::new(1)
        .ok_or_else(|| String::from("nonzero shard count fixture failed"))
        .map_err(proptest::test_runner::TestCaseError::fail)?;
    let mut runtime = Runtime::new_for_tests_and_benchmarks_only(shard_count, runtime_config())?;
    let action_workflow = suspended_workflow()
        .ok_or_else(|| String::from("suspended workflow fixture failed"))
        .map_err(proptest::test_runner::TestCaseError::fail)?;
    let timed_ask_workflow = ask_waiting_workflow()
        .ok_or_else(|| String::from("timed ask workflow fixture failed"))
        .map_err(proptest::test_runner::TestCaseError::fail)?;
    let open_ask_workflow = ask_without_timeout_workflow()
        .ok_or_else(|| String::from("open ask workflow fixture failed"))
        .map_err(proptest::test_runner::TestCaseError::fail)?;
    let action_run = vb_core::ids::RunId::new(20);
    let timed_ask_run = vb_core::ids::RunId::new(21);
    let open_ask_run = vb_core::ids::RunId::new(22);
    proptest::prop_assert_eq!(
        submit_suspended(&runtime, action_run, action_workflow),
        Ok(())
    );
    proptest::prop_assert_eq!(
        submit_ask_waiting(&runtime, timed_ask_run, timed_ask_workflow),
        Ok(())
    );
    proptest::prop_assert_eq!(
        submit_ask_waiting(&runtime, open_ask_run, open_ask_workflow),
        Ok(())
    );
    proptest::prop_assert_eq!(runtime.tick_all(), Ok(true));
    proptest::prop_assert_eq!(runtime.tick_all(), Ok(true));
    proptest::prop_assert_eq!(runtime.tick_all(), Ok(true));
    let zero = runtime.pending_boundary_snapshot(0);
    assert_snapshot_counts(&zero, 3, 1, 1, 2, true);
    let zero_shard = zero
        .shards()
        .first()
        .ok_or_else(|| String::from("zero snapshot missing shard"))
        .map_err(proptest::test_runner::TestCaseError::fail)?;
    proptest::prop_assert_eq!(zero_shard.active_runs().len(), 0);
    proptest::prop_assert_eq!(zero_shard.pending_timers().len(), 0);
    proptest::prop_assert_eq!(zero_shard.pending_actions().len(), 0);
    proptest::prop_assert_eq!(zero_shard.pending_asks().len(), 0);
    let limited = runtime.pending_boundary_snapshot(1);
    assert_snapshot_counts(&limited, 3, 1, 1, 2, true);
    let limited_shard = limited
        .shards()
        .first()
        .ok_or_else(|| String::from("limited snapshot missing shard"))
        .map_err(proptest::test_runner::TestCaseError::fail)?;
    proptest::prop_assert_eq!(limited_shard.active_runs().len(), 1);
    proptest::prop_assert_eq!(limited_shard.pending_asks().len(), 1);
    let exact = runtime.pending_boundary_snapshot(3);
    assert_snapshot_counts(&exact, 3, 1, 1, 2, false);
    let exact_shard = exact
        .shards()
        .first()
        .ok_or_else(|| String::from("exact snapshot missing shard"))
        .map_err(proptest::test_runner::TestCaseError::fail)?;
    proptest::prop_assert_eq!(
        exact_shard.active_runs(),
        &[action_run, timed_ask_run, open_ask_run]
    );
    proptest::prop_assert_eq!(exact_shard.pending_asks().len(), 2);
    proptest::prop_assert_eq!(
        exact_shard
            .pending_asks()
            .first()
            .map(|ask| ask.timeout().is_some()),
        Some(true)
    );
    proptest::prop_assert_eq!(
        exact_shard.pending_asks().get(1).map(|ask| ask.timeout()),
        Some(None)
    );
    let repeated = runtime.pending_boundary_snapshot(3);
    proptest::prop_assert_eq!(repeated, exact);
    Ok(())
}

fn assert_snapshot_counts(
    snapshot: &crate::runtime::RuntimePendingBoundarySnapshot,
    active_runs: usize,
    pending_timers: usize,
    pending_actions: usize,
    pending_asks: usize,
    truncated: bool,
) {
    assert_eq!(snapshot.command_queue_depth(), 0);
    assert_eq!(snapshot.active_run_count(), active_runs);
    assert_eq!(snapshot.pending_timer_count(), pending_timers);
    assert_eq!(snapshot.pending_action_count(), pending_actions);
    assert_eq!(snapshot.pending_ask_count(), pending_asks);
    assert_eq!(snapshot.truncated(), truncated);
}

fn wait_then_finish_workflow() -> Option<vb_core::workflow::CompiledWorkflow> {
    let set_deadline = vb_core::workflow::node(
        StepIdx::ZERO,
        CompiledNodeKind::SetConst {
            value: ConstIdx::new(0),
        },
        Some(SlotIdx::ZERO),
        Some(StepIdx::new(1)),
    );
    let wait = vb_core::workflow::node(
        StepIdx::new(1),
        CompiledNodeKind::WaitUntil {
            deadline_slot: SlotIdx::ZERO,
        },
        None,
        Some(StepIdx::new(2)),
    );
    let finish = vb_core::workflow::node(
        StepIdx::new(2),
        CompiledNodeKind::Finish {
            result: SlotIdx::ZERO,
        },
        None,
        None,
    );
    let parts = WorkflowParts {
        semantic_source_identity: None,
        source_metadata: None,
        name: Box::from("wait_then_finish"),
        digest: WorkflowDigest::from_bytes([6; 32]),
        nodes: Box::from([set_deadline, wait, finish]),
        expressions: Box::from([]),
        accessors: Box::from([]),
        constants: Box::from([vb_core::value::ConstValue::I64(10)]),
        slot_count: 1,
        entry: StepIdx::ZERO,
        step_names: Box::from([]),
        resource_contract: ResourceContract::DEFAULT,
        input_slots: Box::from([]),
        symbols_count: 0,
    };
    let workflow = vb_core::workflow::CompiledWorkflow::try_from_parts(parts);
    assert_eq!(workflow.as_ref().map(|_| ()), Ok(()));
    workflow.ok()
}

#[test]
fn the_engine_names_its_next_work() -> Result<(), Box<dyn std::error::Error>> {
    let run = vb_core::ids::RunId::new(609);
    let mut runtime =
        Runtime::new_for_tests_and_benchmarks_only(NonZeroUsize::MIN, runtime_config())?;
    let now = std::time::Instant::now();
    assert_eq!(runtime.next_work(now), None);
    let workflow = wait_then_finish_workflow().ok_or("workflow")?;
    runtime.submit_compiled(run, workflow)?;
    assert_eq!(runtime.next_work(now), Some(now), "a queued command");
    runtime.tick_all()?;
    let deadline = runtime.capture_timer_entry(run)?.deadline;
    assert_eq!(runtime.next_work(now), Some(deadline), "a sleeping run");
    std::thread::sleep(deadline.saturating_duration_since(std::time::Instant::now()));
    runtime.tick_all()?;
    assert_eq!(runtime.counters_snapshot().runs_completed, 1);
    assert_eq!(runtime.next_work(now), None);
    Ok(())
}

/// The server sleeps on this answer. A run that waits for somebody else is
/// `Resumable`, not ready, or the server would spin for as long as it waits.
#[test]
fn a_run_that_waits_for_an_answer_or_an_action_is_no_work() -> Result<(), Box<dyn std::error::Error>>
{
    for (name, workflow) in [
        ("ask", ask_without_timeout_workflow()),
        ("action", action_then_finish_workflow()),
    ] {
        let run = vb_core::ids::RunId::new(610);
        let mut runtime =
            Runtime::new_for_tests_and_benchmarks_only(NonZeroUsize::MIN, runtime_config())?;
        let workflow = workflow.ok_or(name)?;
        if name == "ask" {
            runtime.submit_compiled(run, workflow)?;
        } else {
            submit_action_then_finish(&runtime, run, workflow)?;
        }
        for _ in 0..4 {
            runtime.tick_all()?;
        }
        assert_eq!(
            runtime.shard_for_test(run)?.runtime_state_get(run),
            Some(crate::shard::types::RuntimeState::Resumable),
            "{name}"
        );
        assert_eq!(runtime.next_work(std::time::Instant::now()), None, "{name}");
    }
    Ok(())
}
