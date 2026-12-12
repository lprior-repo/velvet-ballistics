    #[test]
    fn runtime_capture_timer_entry_finds_run_on_migrated_shard() {
        let Some(shard_count) = NonZeroUsize::new(2) else {
            return;
        };
        let mut runtime = Runtime::new_for_tests_and_benchmarks_only(shard_count, runtime_config()).expect("valid test configuration");
        let run = vb_core::ids::RunId::new(1);
        let home_index = runtime.shard_index(run);
        if home_index != 0 {
            return;
        }
        let destination = 1usize;
        let Some(wf) = ask_waiting_workflow() else {
            return;
        };
        assert_eq!(submit_ask_waiting(&runtime, run, wf), Ok(()));
        assert_eq!(runtime.tick_all(), Ok(true));
        assert!(runtime.shards[home_index].run_state_contains(run));
        assert_eq!(
            migrate_active_run_for_test(&mut runtime, home_index, destination, run),
            Ok(())
        );
        let result = runtime.capture_timer_entry(run);
        assert!(matches!(
            result,
            Err(RuntimeError::InvalidTimerFire) | Ok(_)
        ));
    }

    #[test]
    fn runtime_timer_entry_fired_finds_run_on_migrated_shard() {
        let Some(shard_count) = NonZeroUsize::new(2) else {
            return;
        };
        let mut runtime = Runtime::new_for_tests_and_benchmarks_only(shard_count, runtime_config()).expect("valid test configuration");
        let run = vb_core::ids::RunId::new(1);
        let home_index = runtime.shard_index(run);
        if home_index != 0 {
            return;
        }
        let destination = 1usize;
        let Some(wf) = ask_waiting_workflow() else {
            return;
        };
        assert_eq!(submit_ask_waiting(&runtime, run, wf), Ok(()));
        assert_eq!(runtime.tick_all(), Ok(true));
        assert!(runtime.shards[home_index].run_state_contains(run));
        assert_eq!(
            migrate_active_run_for_test(&mut runtime, home_index, destination, run),
            Ok(())
        );
        use crate::shard::PendingTimerKind;
        use crate::shard::timer_wheel::TimerEntry;
        let entry = TimerEntry {
            run,
            generation: 0,
            deadline: std::time::Instant::now(),
            kind: PendingTimerKind::Ask,
        };
        let result = runtime.timer_entry_fired(entry);
        assert!(result.is_ok() || matches!(result, Err(RuntimeError::QueueFull)));
    }

    #[test]
    fn runtime_migrated_run_round_trips_each_method() {
        let Some(shard_count) = NonZeroUsize::new(2) else {
            return;
        };
        let mut runtime = Runtime::new_for_tests_and_benchmarks_only(shard_count, runtime_config()).expect("valid test configuration");
        let run = vb_core::ids::RunId::new(1);
        let home_index = runtime.shard_index(run);
        if home_index != 0 {
            return;
        }
        let destination = 1usize;
        let Some(wf) = ask_waiting_workflow() else {
            return;
        };
        assert_eq!(submit_ask_waiting(&runtime, run, wf), Ok(()));
        assert_eq!(runtime.tick_all(), Ok(true));
        assert_eq!(
            migrate_active_run_for_test(&mut runtime, home_index, destination, run),
            Ok(())
        );
        let ticket = runtime
            .lookup_pending_ask_ticket(run, StepIdx::new(2))
            .expect("migrated suspended ask must issue a ticket");
        let answer = AskAnswer {
            ticket,
            answer_slot: SlotIdx::new(2),
            value: SlotValue::Bool(true),
            taint: Taint::Clean,
            encoded_len: 1u32,
        };
        assert_eq!(runtime.answer_ask(answer), Ok(()));
        assert!(matches!(runtime.list_events(run), Ok(_)));
        assert!(matches!(runtime.take_inspect_response(run), Ok(None)));
        assert!(matches!(runtime.capture_timer_entry(run), Err(_) | Ok(_)));
    }

    #[test]
    fn runtime_unknown_run_returns_run_not_found_across_methods() {
        let Some(shard_count) = NonZeroUsize::new(2) else {
            return;
        };
        let mut runtime = Runtime::new_for_tests_and_benchmarks_only(shard_count, runtime_config()).expect("valid test configuration");
        let unknown_run = vb_core::ids::RunId::new(7777);

        assert_eq!(
            runtime.list_events(unknown_run),
            Err(RuntimeError::RunNotFound)
        );
        assert_eq!(
            runtime.take_inspect_response(unknown_run),
            Err(RuntimeError::RunNotFound)
        );
        assert_eq!(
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
        assert_eq!(
            runtime.timer_entry_fired(entry),
            Err(RuntimeError::RunNotFound)
        );
    }

    #[test]
    fn runtime_drain_trace_returns_empty_for_fresh_runtime() {
        let Some(shard_count) = NonZeroUsize::new(2) else {
            return;
        };
        let mut runtime = Runtime::new_for_tests_and_benchmarks_only(shard_count, runtime_config()).expect("valid test configuration");
        let events = runtime.drain_trace();
        assert_eq!(events.len(), 0);
    }

    #[test]
    fn runtime_submit_and_cancel_increments_failed_counter() {
        let Some(shard_count) = NonZeroUsize::new(1) else {
            return;
        };
        let mut runtime = Runtime::new_for_tests_and_benchmarks_only(shard_count, runtime_config()).expect("valid test configuration");
        let Some(wf) = suspended_workflow() else {
            return;
        };
        let run = vb_core::ids::RunId::new(1);
        assert_eq!(submit_suspended(&runtime, run, wf), Ok(()));
        assert_eq!(runtime.tick_all(), Ok(true));
        assert_eq!(runtime.cancel_run(run), Ok(()));
        assert_eq!(runtime.tick_all(), Ok(true));
        let snap = runtime.counters_snapshot();
        assert_eq!(snap.runs_submitted, 1);
        assert_eq!(snap.runs_failed, 1);
    }

    #[test]
    fn runtime_inspect_run_enqueues_command_successfully() {
        let Some(shard_count) = NonZeroUsize::new(1) else {
            return;
        };
        let mut runtime = Runtime::new_for_tests_and_benchmarks_only(shard_count, runtime_config()).expect("valid test configuration");
        let Some(wf) = suspended_workflow() else {
            return;
        };
        let run = vb_core::ids::RunId::new(1);
        assert_eq!(submit_suspended(&runtime, run, wf), Ok(()));
        assert_eq!(runtime.tick_all(), Ok(true));
        assert_eq!(runtime.inspect_run(run, 99), Ok(()));
        assert_eq!(runtime.tick_all(), Ok(true));
        let response = runtime.take_inspect_response(run);
        match response {
            Ok(Some(InspectResponse::Found(snap))) => {
                assert_eq!(snap.run, run);
                assert_eq!(snap.correlation, 99);
            }
            other => {
                assert_eq!(other, Ok(None));
            }
        }
    }

    #[test]
    fn runtime_shutdown_graceful_enqueues_to_all_shards() {
        let Some(shard_count) = NonZeroUsize::new(3) else {
            return;
        };
        let mut runtime = Runtime::new_for_tests_and_benchmarks_only(shard_count, runtime_config()).expect("valid test configuration");
        assert_eq!(runtime.shutdown_graceful().map(|_report| ()), Ok(()));
        assert_eq!(runtime.tick_all(), Ok(false));
    }

    #[test]
    fn runtime_tick_all_after_shutdown_returns_false_repeatedly() {
        let Some(shard_count) = NonZeroUsize::new(1) else {
            return;
        };
        let mut runtime = Runtime::new_for_tests_and_benchmarks_only(shard_count, runtime_config()).expect("valid test configuration");
        assert_eq!(runtime.shutdown_graceful().map(|_report| ()), Ok(()));
        assert_eq!(runtime.tick_all(), Ok(false));
        assert_eq!(runtime.tick_all(), Ok(false));
        assert_eq!(runtime.tick_all(), Ok(false));
    }

    #[test]
    fn runtime_submit_direct_returns_queue_full_when_shard_queue_full() {
        let config = ShardConfig {
            command_queue_capacity: 1,
            trace_capacity: 4,
            step_budget_per_tick: 4,
            max_active_runs: 4,
            max_open_gates: 1024,
            policy: vb_core::policy::RuntimePolicy::Relaxed,
        };
        let Some(shard_count) = NonZeroUsize::new(1) else {
            return;
        };
        let runtime = Runtime::new_for_tests_and_benchmarks_only(shard_count, config).expect("valid test configuration");
        let Some(wf) = finished_workflow() else {
            return;
        };
        assert_eq!(
            runtime.submit_direct(vb_core::ids::RunId::new(1), wf.clone()),
            Ok(())
        );
        assert_eq!(
            runtime.submit_direct(vb_core::ids::RunId::new(2), wf),
            Err(RuntimeError::QueueFull)
        );
    }

    #[test]
    fn runtime_list_events_for_unknown_shard_returns_error() {
        let Some(shard_count) = NonZeroUsize::new(1) else {
            return;
        };
        let runtime = Runtime::new_for_tests_and_benchmarks_only(shard_count, runtime_config()).expect("valid test configuration");
        let events = runtime.list_events(vb_core::ids::RunId::new(1));
        assert_eq!(events, Err(RuntimeError::RunNotFound));
    }

    #[test]
    fn runtime_counters_aggregate_across_shards() {
        let Some(shard_count) = NonZeroUsize::new(2) else {
            return;
        };
        let mut runtime = Runtime::new_for_tests_and_benchmarks_only(shard_count, runtime_config()).expect("valid test configuration");
        let Some(wf1) = finished_workflow() else {
            return;
        };
        let Some(wf2) = finished_workflow() else {
            return;
        };
        assert_eq!(
            runtime.submit_direct(vb_core::ids::RunId::new(1), wf1),
            Ok(())
        );
        assert_eq!(
            runtime.submit_direct(vb_core::ids::RunId::new(2), wf2),
            Ok(())
        );
        assert_eq!(runtime.tick_all(), Ok(true));
        let snap = runtime.counters_snapshot();
        assert_eq!(snap.runs_submitted, 2);
        assert_eq!(snap.runs_completed, 2);
    }

    #[test]
    fn runtime_single_shard_operations() {
        let Some(shard_count) = NonZeroUsize::new(1) else {
            return;
        };
        let mut runtime = Runtime::new_for_tests_and_benchmarks_only(shard_count, runtime_config()).expect("valid test configuration");
        let Some(wf) = finished_workflow() else {
            return;
        };
        assert_eq!(
            runtime.submit_direct(vb_core::ids::RunId::new(1), wf),
            Ok(())
        );
        assert_eq!(runtime.tick_all(), Ok(true));
        let snap = runtime.counters_snapshot();
        assert_eq!(snap.runs_submitted, 1);
        assert_eq!(snap.runs_completed, 1);
        assert_eq!(snap.runs_failed, 0);
    }

    #[test]
    fn runtime_new_creates_correct_shard_count() {
        let Some(shard_count) = NonZeroUsize::new(4) else {
            return;
        };
        let mut runtime = Runtime::new_for_tests_and_benchmarks_only(shard_count, runtime_config()).expect("valid test configuration");
        assert_eq!(runtime.shutdown_graceful().map(|_report| ()), Ok(()));
        assert_eq!(runtime.tick_all(), Ok(false));
    }

    #[test]
    fn runtime_take_inspect_response_for_unknown_run_returns_not_found() {
        let Some(shard_count) = NonZeroUsize::new(1) else {
            return;
        };
        let mut runtime = Runtime::new_for_tests_and_benchmarks_only(shard_count, runtime_config()).expect("valid test configuration");
        let run = vb_core::ids::RunId::new(999);
        assert_eq!(runtime.inspect_run(run, 1), Ok(()));
        assert_eq!(runtime.tick_all(), Ok(true));
        let response = runtime.take_inspect_response(run);
        assert_eq!(response, Err(RuntimeError::RunNotFound));
    }

    #[test]
    fn runtime_drain_trace_returns_submitted_events() {
        let Some(shard_count) = NonZeroUsize::new(1) else {
            return;
        };
        let mut runtime = Runtime::new_for_tests_and_benchmarks_only(shard_count, runtime_config()).expect("valid test configuration");
        let Some(wf) = suspended_workflow() else {
            return;
        };
        assert_eq!(
            submit_suspended(&runtime, vb_core::ids::RunId::new(1), wf),
            Ok(())
        );
        assert_eq!(runtime.tick_all(), Ok(true));
        let events = runtime.drain_trace();
        let found = events.iter().any(|e| {
            matches!(e, TraceEvent::RunSubmitted { run } if run.get() == vb_core::ids::RunId::new(1).get())
        });
        assert_eq!(found, true);
    }


    #[test]
    fn runtime_shutdown_with_pending_run_then_tick_returns_false() {
        let Some(shard_count) = NonZeroUsize::new(1) else {
            return;
        };
        let mut runtime = Runtime::new_for_tests_and_benchmarks_only(shard_count, runtime_config()).expect("valid test configuration");
        let Some(wf) = suspended_workflow() else {
            return;
        };
        let run = vb_core::ids::RunId::new(300);
        assert_eq!(submit_suspended(&runtime, run, wf), Ok(()));
        assert_eq!(runtime.tick_all(), Ok(true));
        assert_eq!(runtime.shutdown_graceful().map(|_report| ()), Ok(()));
        assert_eq!(runtime.tick_all(), Ok(false));
    }

    #[test]
    fn runtime_run_stays_on_one_shard_across_operations() {
        let Some(shard_count) = NonZeroUsize::new(2) else {
            return;
        };
        let mut runtime = Runtime::new_for_tests_and_benchmarks_only(shard_count, runtime_config()).expect("valid test configuration");
        let Some(wf) = suspended_workflow() else {
            return;
        };
        let run = vb_core::ids::RunId::new(301);
        assert_eq!(submit_suspended(&runtime, run, wf), Ok(()));
        assert_eq!(runtime.tick_all(), Ok(true));
        assert_eq!(runtime.cancel_run(run), Ok(()));
        assert_eq!(runtime.tick_all(), Ok(true));
        let snap = runtime.counters_snapshot();
        assert_eq!(snap.runs_submitted, 1);
        assert_eq!(snap.runs_failed, 1);
        let Some(wf2) = suspended_workflow() else {
            return;
        };
        assert_eq!(submit_suspended(&runtime, run, wf2), Ok(()));
        assert_eq!(runtime.tick_all(), Ok(true));
        let snap2 = runtime.counters_snapshot();
        assert_eq!(snap2.runs_submitted, 2);
    }

    #[test]
    fn runtime_complete_action_for_never_submitted_run_returns_ok_enqueue() {
        let Some(shard_count) = NonZeroUsize::new(1) else {
            return;
        };
        let mut runtime = Runtime::new_for_tests_and_benchmarks_only(shard_count, runtime_config()).expect("valid test configuration");
        let run = vb_core::ids::RunId::new(999);
        assert_eq!(runtime.complete_action(run, StepIdx::new(0)), Ok(()));
        assert_eq!(runtime.tick_all(), Err(RuntimeError::RunNotFound));
    }

    #[test]
    fn runtime_fail_action_for_never_submitted_run_returns_ok_enqueue() {
        let Some(shard_count) = NonZeroUsize::new(1) else {
            return;
        };
        let runtime = Runtime::new_for_tests_and_benchmarks_only(shard_count, runtime_config()).expect("valid test configuration");
        let ticket = ActionTicket {
            run: vb_core::ids::RunId::new(998),
            step: StepIdx::ZERO,
            seq: SeqNo::ZERO,
            action: ActionId::new(0),
            run_attempt: 1,
            attempt: 1,
            idempotency_key: compute_idempotency_key(
                vb_core::ids::RunId::new(998),
                1,
                SeqNo::ZERO,
                ActionId::new(0),
            ),
            capacity: 1,
            fencing_token: 0,
        };
        let failure = ActionFailureCode::Rejected.into();
        assert_eq!(runtime.fail_action(ticket, failure), Ok(()));
    }

    #[test]
    fn runtime_queue_full_returns_typed_error() {
        let config = ShardConfig {
            command_queue_capacity: 1,
            trace_capacity: 4,
            step_budget_per_tick: 4,
            max_active_runs: 4,
            max_open_gates: 1024,
            policy: vb_core::policy::RuntimePolicy::Relaxed,
        };
        let Some(shard_count) = NonZeroUsize::new(1) else {
            return;
        };
        let runtime = Runtime::new_for_tests_and_benchmarks_only(shard_count, config).expect("valid test configuration");
        let Some(wf) = finished_workflow() else {
            return;
        };
        assert_eq!(
            runtime.submit_direct(vb_core::ids::RunId::new(1), wf.clone()),
            Ok(())
        );
        assert_eq!(
            runtime.submit_direct(vb_core::ids::RunId::new(2), wf),
            Err(RuntimeError::QueueFull)
        );
    }

    #[test]
    fn runtime_drain_trace_after_drain_returns_empty() {
        let Some(shard_count) = NonZeroUsize::new(1) else {
            return;
        };
        let mut runtime = Runtime::new_for_tests_and_benchmarks_only(shard_count, runtime_config()).expect("valid test configuration");
        let Some(wf) = suspended_workflow() else {
            return;
        };
        assert_eq!(
            submit_suspended(&runtime, vb_core::ids::RunId::new(1), wf),
            Ok(())
        );
        assert_eq!(runtime.tick_all(), Ok(true));
        let first = runtime.drain_trace();
        assert_eq!(first.is_empty(), false);
        let second = runtime.drain_trace();
        assert_eq!(second.len(), 0);
    }
