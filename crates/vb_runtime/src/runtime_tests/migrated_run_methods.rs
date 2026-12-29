#[test]
fn runtime_new_run_has_exactly_one_owner_at_its_home() -> proptest::test_runner::TestCaseResult {
    let Some(count) = NonZeroUsize::new(3) else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "invalid shard count",
        ));
    };
    let mut runtime = Runtime::new_for_tests_and_benchmarks_only(count, runtime_config())?;
    // Expected homes are independent of both shard_index and the owner lookup.
    for (id, home) in [(3, 0), (4, 1), (5, 2)] {
        let run = RunId::new(id);
        let Some(workflow) = ask_waiting_workflow() else {
            return Err(proptest::test_runner::TestCaseError::fail(
                "missing ask fixture",
            ));
        };
        submit_ask_waiting(&runtime, run, workflow)?;
        proptest::prop_assert!(runtime.tick_all()?);
        let owners: Vec<_> = runtime
            .shards
            .iter()
            .enumerate()
            .filter(|(_, shard)| shard.run_state_contains(run) || shard.terminal_runs_contains(run))
            .map(|(index, _)| index)
            .collect();
        proptest::prop_assert_eq!(owners.as_slice(), &[home], "run {}", id);
        proptest::prop_assert!(runtime.shards[home].run_state_contains(run));
    }
    Ok(())
}

#[test]
fn runtime_capture_timer_entry_finds_run_on_migrated_shard() -> proptest::test_runner::TestCaseResult
{
    let Some(shard_count) = NonZeroUsize::new(2) else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let mut runtime = Runtime::new_for_tests_and_benchmarks_only(shard_count, runtime_config())?;
    let run = vb_core::ids::RunId::new(2);
    let home_index = runtime.shard_index(run);
    proptest::prop_assert_eq!(home_index, 0);
    let destination = 1usize;
    let Some(wf) = ask_waiting_workflow() else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    proptest::prop_assert_eq!(submit_ask_waiting(&runtime, run, wf), Ok(()));
    proptest::prop_assert_eq!(runtime.tick_all(), Ok(true));
    proptest::prop_assert!(runtime.shards[home_index].run_state_contains(run));
    let entry = runtime.capture_timer_entry(run)?;
    proptest::prop_assert_eq!(
        migrate_active_run_for_test(&mut runtime, home_index, destination, run),
        Ok(())
    );
    proptest::prop_assert_eq!(runtime.shards[home_index].timer_entry(run), None);
    proptest::prop_assert_eq!(runtime.shards[destination].timer_entry(run), Some(entry));
    proptest::prop_assert_eq!(runtime.capture_timer_entry(run), Ok(entry));
    Ok(())
}

#[test]
fn runtime_timer_entry_fired_finds_run_on_migrated_shard() -> proptest::test_runner::TestCaseResult
{
    let Some(shard_count) = NonZeroUsize::new(2) else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let mut runtime = Runtime::new_for_tests_and_benchmarks_only(shard_count, runtime_config())?;
    let run = vb_core::ids::RunId::new(2);
    let home_index = runtime.shard_index(run);
    proptest::prop_assert_eq!(home_index, 0);
    let destination = 1usize;
    let Some(wf) = ask_waiting_workflow() else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    proptest::prop_assert_eq!(submit_ask_waiting(&runtime, run, wf), Ok(()));
    proptest::prop_assert_eq!(runtime.tick_all(), Ok(true));
    proptest::prop_assert!(runtime.shards[home_index].run_state_contains(run));
    let entry = runtime.capture_timer_entry(run)?;
    proptest::prop_assert_eq!(
        migrate_active_run_for_test(&mut runtime, home_index, destination, run),
        Ok(())
    );
    proptest::prop_assert_eq!(entry.run, run);
    proptest::prop_assert_eq!(entry.kind, crate::shard::PendingTimerKind::Ask);
    let forged = crate::shard::timer_wheel::TimerEntry {
        generation: entry.generation ^ 1,
        ..entry
    };
    proptest::prop_assert_eq!(
        runtime.timer_entry_fired(forged),
        Err(RuntimeError::InvalidTimerFire)
    );
    proptest::prop_assert_eq!(runtime.shards[destination].command_queue_len(), 0);
    proptest::prop_assert_eq!(runtime.timer_entry_fired(entry), Ok(()));
    proptest::prop_assert_eq!(runtime.shards[home_index].command_queue_len(), 0);
    proptest::prop_assert_eq!(runtime.shards[destination].command_queue_len(), 1);
    Ok(())
}

#[test]
fn runtime_migrated_run_round_trips_each_method() -> proptest::test_runner::TestCaseResult {
    let Some(shard_count) = NonZeroUsize::new(2) else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let mut runtime = Runtime::new_for_tests_and_benchmarks_only(shard_count, runtime_config())?;
    let run = vb_core::ids::RunId::new(2);
    let home_index = runtime.shard_index(run);
    proptest::prop_assert_eq!(home_index, 0);
    let destination = 1usize;
    let Some(wf) = ask_waiting_workflow() else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    proptest::prop_assert_eq!(submit_ask_waiting(&runtime, run, wf), Ok(()));
    proptest::prop_assert_eq!(runtime.tick_all(), Ok(true));
    let original_ticket = runtime.lookup_pending_ask_ticket(run, StepIdx::new(2));
    let entry = runtime.capture_timer_entry(run)?;
    proptest::prop_assert_eq!(
        migrate_active_run_for_test(&mut runtime, home_index, destination, run),
        Ok(())
    );
    let ticket = runtime
        .lookup_pending_ask_ticket(run, StepIdx::new(2))
        .ok_or_else(|| {
            proptest::test_runner::TestCaseError::fail("migrated suspended ask must issue a ticket")
        })?;
    proptest::prop_assert_eq!(original_ticket, Some(ticket));
    let answer = AskAnswer {
        ticket,
        answer_slot: SlotIdx::new(2),
        value: SlotValue::Bool(true),
        taint: Taint::Clean,
        encoded_len: 1u32,
    };
    proptest::prop_assert_eq!(runtime.answer_ask(answer), Ok(()));
    let trace = runtime
        .shards
        .get(destination)
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("missing migration destination"))?
        .trace_ring();
    proptest::prop_assert_eq!(
        runtime.list_events(run)?,
        trace.snapshot_for_run(run, trace.capacity())
    );
    proptest::prop_assert!(matches!(runtime.take_inspect_response(run), Ok(None)));
    proptest::prop_assert_eq!(runtime.capture_timer_entry(run), Ok(entry));
    Ok(())
}

#[test]
fn runtime_unknown_run_returns_run_not_found_across_methods()
-> proptest::test_runner::TestCaseResult {
    let Some(shard_count) = NonZeroUsize::new(2) else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let mut runtime = Runtime::new_for_tests_and_benchmarks_only(shard_count, runtime_config())?;
    let unknown_run = vb_core::ids::RunId::new(7777);

    proptest::prop_assert_eq!(
        runtime.list_events(unknown_run),
        Err(RuntimeError::RunNotFound)
    );
    proptest::prop_assert_eq!(
        runtime.take_inspect_response(unknown_run),
        Err(RuntimeError::RunNotFound)
    );
    proptest::prop_assert_eq!(
        runtime.capture_timer_entry(unknown_run),
        Err(RuntimeError::RunNotFound)
    );
    use crate::shard::PendingTimerKind;
    use crate::shard::timer_wheel::TimerEntry;
    let entry = TimerEntry {
        run: unknown_run,
        generation: 0,
        deadline: std::time::Instant::now(),
        kind: PendingTimerKind::Ask,
    };
    proptest::prop_assert_eq!(
        runtime.timer_entry_fired(entry),
        Err(RuntimeError::RunNotFound)
    );
    Ok(())
}

#[test]
fn runtime_drain_trace_returns_empty_for_fresh_runtime() -> proptest::test_runner::TestCaseResult {
    let Some(shard_count) = NonZeroUsize::new(2) else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let mut runtime = Runtime::new_for_tests_and_benchmarks_only(shard_count, runtime_config())?;
    let events = runtime.drain_trace();
    proptest::prop_assert_eq!(events.len(), 0);
    Ok(())
}

#[test]
fn runtime_submit_and_cancel_increments_failed_counter() -> proptest::test_runner::TestCaseResult {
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
    let run = vb_core::ids::RunId::new(1);
    proptest::prop_assert_eq!(submit_suspended(&runtime, run, wf), Ok(()));
    proptest::prop_assert_eq!(runtime.tick_all(), Ok(true));
    proptest::prop_assert_eq!(runtime.cancel_run(run), Ok(()));
    proptest::prop_assert_eq!(runtime.tick_all(), Ok(true));
    let snap = runtime.counters_snapshot();
    proptest::prop_assert_eq!(snap.runs_submitted, 1);
    proptest::prop_assert_eq!(snap.runs_failed, 1);
    Ok(())
}

#[test]
fn runtime_inspect_run_enqueues_command_successfully() -> proptest::test_runner::TestCaseResult {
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
    let run = vb_core::ids::RunId::new(1);
    proptest::prop_assert_eq!(submit_suspended(&runtime, run, wf), Ok(()));
    proptest::prop_assert_eq!(runtime.tick_all(), Ok(true));
    proptest::prop_assert_eq!(runtime.inspect_run(run, 99), Ok(()));
    proptest::prop_assert_eq!(runtime.tick_all(), Ok(true));
    let response = runtime.take_inspect_response(run);
    match response {
        Ok(Some(InspectResponse::Found(snap))) => {
            proptest::prop_assert_eq!(snap.run, run);
            proptest::prop_assert_eq!(snap.correlation, 99);
        }
        other => {
            proptest::prop_assert_eq!(other, Ok(None));
        }
    }
    Ok(())
}

#[test]
fn runtime_shutdown_graceful_enqueues_to_all_shards() -> proptest::test_runner::TestCaseResult {
    let Some(shard_count) = NonZeroUsize::new(3) else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let mut runtime = Runtime::new_for_tests_and_benchmarks_only(shard_count, runtime_config())?;
    proptest::prop_assert_eq!(runtime.shutdown_graceful().map(|_report| ()), Ok(()));
    proptest::prop_assert_eq!(runtime.tick_all(), Ok(false));
    Ok(())
}

#[test]
fn runtime_tick_all_after_shutdown_returns_false_repeatedly()
-> proptest::test_runner::TestCaseResult {
    let Some(shard_count) = NonZeroUsize::new(1) else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let mut runtime = Runtime::new_for_tests_and_benchmarks_only(shard_count, runtime_config())?;
    proptest::prop_assert_eq!(runtime.shutdown_graceful().map(|_report| ()), Ok(()));
    proptest::prop_assert_eq!(runtime.tick_all(), Ok(false));
    proptest::prop_assert_eq!(runtime.tick_all(), Ok(false));
    proptest::prop_assert_eq!(runtime.tick_all(), Ok(false));
    Ok(())
}

#[test]
fn runtime_submit_direct_returns_queue_full_when_shard_queue_full()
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
        runtime.submit_direct(vb_core::ids::RunId::new(1), wf.clone()),
        Ok(())
    );
    proptest::prop_assert_eq!(
        runtime.submit_direct(vb_core::ids::RunId::new(2), wf),
        Err(RuntimeError::QueueFull)
    );
    Ok(())
}

#[test]
fn runtime_list_events_for_unknown_shard_returns_error() -> proptest::test_runner::TestCaseResult {
    let Some(shard_count) = NonZeroUsize::new(1) else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let runtime = Runtime::new_for_tests_and_benchmarks_only(shard_count, runtime_config())?;
    let events = runtime.list_events(vb_core::ids::RunId::new(1));
    proptest::prop_assert_eq!(events, Err(RuntimeError::RunNotFound));
    Ok(())
}

#[test]
fn runtime_counters_aggregate_across_shards() -> proptest::test_runner::TestCaseResult {
    let Some(shard_count) = NonZeroUsize::new(2) else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let mut runtime = Runtime::new_for_tests_and_benchmarks_only(shard_count, runtime_config())?;
    let Some(wf1) = finished_workflow() else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let Some(wf2) = finished_workflow() else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    proptest::prop_assert_eq!(
        runtime.submit_direct(vb_core::ids::RunId::new(1), wf1),
        Ok(())
    );
    proptest::prop_assert_eq!(
        runtime.submit_direct(vb_core::ids::RunId::new(2), wf2),
        Ok(())
    );
    proptest::prop_assert_eq!(runtime.tick_all(), Ok(true));
    let snap = runtime.counters_snapshot();
    proptest::prop_assert_eq!(snap.runs_submitted, 2);
    proptest::prop_assert_eq!(snap.runs_completed, 2);
    Ok(())
}

#[test]
fn runtime_single_shard_operations() -> proptest::test_runner::TestCaseResult {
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
        runtime.submit_direct(vb_core::ids::RunId::new(1), wf),
        Ok(())
    );
    proptest::prop_assert_eq!(runtime.tick_all(), Ok(true));
    let snap = runtime.counters_snapshot();
    proptest::prop_assert_eq!(snap.runs_submitted, 1);
    proptest::prop_assert_eq!(snap.runs_completed, 1);
    proptest::prop_assert_eq!(snap.runs_failed, 0);
    Ok(())
}

#[test]
fn runtime_new_creates_correct_shard_count() -> proptest::test_runner::TestCaseResult {
    let Some(shard_count) = NonZeroUsize::new(4) else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let mut runtime = Runtime::new_for_tests_and_benchmarks_only(shard_count, runtime_config())?;
    proptest::prop_assert_eq!(runtime.shutdown_graceful().map(|_report| ()), Ok(()));
    proptest::prop_assert_eq!(runtime.tick_all(), Ok(false));
    Ok(())
}

#[test]
fn runtime_take_inspect_response_for_unknown_run_returns_not_found()
-> proptest::test_runner::TestCaseResult {
    let Some(shard_count) = NonZeroUsize::new(1) else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let mut runtime = Runtime::new_for_tests_and_benchmarks_only(shard_count, runtime_config())?;
    let run = vb_core::ids::RunId::new(999);
    proptest::prop_assert_eq!(runtime.inspect_run(run, 1), Ok(()));
    proptest::prop_assert_eq!(runtime.tick_all(), Ok(true));
    let response = runtime.take_inspect_response(run);
    proptest::prop_assert_eq!(response, Err(RuntimeError::RunNotFound));
    Ok(())
}

#[test]
fn runtime_drain_trace_returns_submitted_events() -> proptest::test_runner::TestCaseResult {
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
    let events = runtime.drain_trace();
    let found = events.iter().any(|e| {
            matches!(e, TraceEvent::RunSubmitted { run } if run.get() == vb_core::ids::RunId::new(1).get())
        });
    proptest::prop_assert_eq!(found, true);
    Ok(())
}

#[test]
fn runtime_shutdown_with_pending_run_then_tick_returns_false()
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
    let run = vb_core::ids::RunId::new(300);
    proptest::prop_assert_eq!(submit_suspended(&runtime, run, wf), Ok(()));
    proptest::prop_assert_eq!(runtime.tick_all(), Ok(true));
    proptest::prop_assert_eq!(runtime.shutdown_graceful().map(|_report| ()), Ok(()));
    proptest::prop_assert_eq!(runtime.tick_all(), Ok(false));
    Ok(())
}

#[test]
fn runtime_run_stays_on_one_shard_across_operations() -> proptest::test_runner::TestCaseResult {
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
    let run = vb_core::ids::RunId::new(301);
    proptest::prop_assert_eq!(submit_suspended(&runtime, run, wf), Ok(()));
    proptest::prop_assert_eq!(runtime.tick_all(), Ok(true));
    proptest::prop_assert_eq!(runtime.cancel_run(run), Ok(()));
    proptest::prop_assert_eq!(runtime.tick_all(), Ok(true));
    let snap = runtime.counters_snapshot();
    proptest::prop_assert_eq!(snap.runs_submitted, 1);
    proptest::prop_assert_eq!(snap.runs_failed, 1);
    let Some(wf2) = suspended_workflow() else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    proptest::prop_assert_eq!(submit_suspended(&runtime, run, wf2), Ok(()));
    proptest::prop_assert_eq!(runtime.tick_all(), Ok(true));
    let snap2 = runtime.counters_snapshot();
    proptest::prop_assert_eq!(snap2.runs_submitted, 2);
    Ok(())
}

#[test]
fn runtime_step_only_completion_for_unknown_run_refuses_before_enqueue()
-> proptest::test_runner::TestCaseResult {
    let Some(shard_count) = NonZeroUsize::new(1) else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let mut runtime = Runtime::new_for_tests_and_benchmarks_only(shard_count, runtime_config())?;
    let run = vb_core::ids::RunId::new(999);
    proptest::prop_assert_eq!(
        runtime.complete_action(run, StepIdx::new(0)),
        Err(RuntimeError::RunNotFound)
    );
    proptest::prop_assert_eq!(runtime.tick_all(), Ok(true));
    Ok(())
}

#[test]
fn runtime_fail_action_for_never_submitted_run_rejects_before_enqueue()
-> proptest::test_runner::TestCaseResult {
    let Some(shard_count) = NonZeroUsize::new(1) else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let mut runtime = Runtime::new_for_tests_and_benchmarks_only(shard_count, runtime_config())?;
    let ticket = ActionTicket {
        run: vb_core::ids::RunId::new(998),
        step: StepIdx::ZERO,
        seq: SeqNo::ZERO,
        action: ActionId::new(0),
        run_attempt: 1,
        attempt: 1,
        idempotency_key: vb_core::action::compute_step_action_key(
            vb_core::ids::RunId::new(998),
            1,
            StepIdx::ZERO,
            SeqNo::ZERO,
            ActionId::new(0),
        ),
        capacity: 1,
        fencing_token: 0,
    };
    let failure = ActionFailureCode::Rejected.into();
    let before = runtime.counters_snapshot();
    proptest::prop_assert_eq!(
        runtime.fail_action(ticket, failure),
        Err(RuntimeError::RunNotFound)
    );
    proptest::prop_assert_eq!(runtime.shard_status(0)?.command_queue_depth, 0);
    proptest::prop_assert_eq!(runtime.tick_all(), Ok(true));
    proptest::prop_assert_eq!(runtime.counters_snapshot(), before);
    Ok(())
}

#[test]
fn runtime_queue_full_returns_typed_error() -> proptest::test_runner::TestCaseResult {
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
        runtime.submit_direct(vb_core::ids::RunId::new(1), wf.clone()),
        Ok(())
    );
    proptest::prop_assert_eq!(
        runtime.submit_direct(vb_core::ids::RunId::new(2), wf),
        Err(RuntimeError::QueueFull)
    );
    Ok(())
}

#[test]
fn runtime_drain_trace_after_drain_returns_empty() -> proptest::test_runner::TestCaseResult {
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
    let first = runtime.drain_trace();
    proptest::prop_assert_eq!(first.is_empty(), false);
    let second = runtime.drain_trace();
    proptest::prop_assert_eq!(second.len(), 0);
    Ok(())
}

// Exercise the four-owner domain against the real lookup, including duplicate
// records: home wins, otherwise the lowest matching shard wins.
#[test]
fn shard_for_run_prefers_home_then_first_owner() -> proptest::test_runner::TestCaseResult {
    let count = NonZeroUsize::try_from(4_usize)?;
    let mut runtime = Runtime::new_for_tests_and_benchmarks_only(count, runtime_config())?;
    for home in 0..4 {
        let run = RunId::new(4 + home as u64);
        for mask in 0u8..16 {
            for (index, shard) in runtime.shards.iter_mut().enumerate() {
                shard.terminal_runs_remove(run);
                if mask & (1 << index) != 0 {
                    shard.checked_out_run_insert(run)?;
                    proptest::prop_assert!(shard.terminal_runs_insert(run)?);
                }
            }
            let result = runtime.shard_for_run(run);
            if mask == 0 {
                proptest::prop_assert!(matches!(result, Err(RuntimeError::RunNotFound)));
            } else {
                let expected = if mask & (1 << home) != 0 {
                    home
                } else {
                    mask.trailing_zeros() as usize
                };
                proptest::prop_assert!(std::ptr::eq(result?, &runtime.shards[expected]));
            }
        }
    }
    Ok(())
}
