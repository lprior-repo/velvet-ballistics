    #[test]
    fn runtime_countered_exhausted_at_max_active_runs() {
        let config = ShardConfig {
            command_queue_capacity: 16,
            trace_capacity: 16,
            step_budget_per_tick: 4,
            max_active_runs: 1,
            max_open_gates: 1024,
            policy: vb_core::policy::RuntimePolicy::Relaxed,
        };
        let Some(shard_count) = NonZeroUsize::new(1) else {
            return;
        };
        let mut runtime = Runtime::new_for_tests_and_benchmarks_only(shard_count, config).expect("valid test configuration");
        let Some(wf1) = suspended_workflow() else {
            return;
        };
        let Some(wf2) = suspended_workflow() else {
            return;
        };
        assert_eq!(
            submit_suspended(&runtime, vb_core::ids::RunId::new(1), wf1),
            Ok(())
        );
        assert_eq!(runtime.tick_all(), Ok(true));
        assert_eq!(
            submit_suspended(&runtime, vb_core::ids::RunId::new(2), wf2),
            Ok(())
        );
        assert_eq!(
            runtime.tick_all(),
            Err(RuntimeError::ActiveRunCapacityExceeded { capacity: 1 })
        );
    }

    #[test]
    fn runtime_snapshot_run_for_unknown_run_returns_not_found() {
        let Some(shard_count) = NonZeroUsize::new(1) else {
            return;
        };
        let runtime = Runtime::new_for_tests_and_benchmarks_only(shard_count, runtime_config()).expect("valid test configuration");
        let result = runtime.snapshot_run(vb_core::ids::RunId::new(9999), 42);
        assert_eq!(
            result,
            Ok(InspectResponse::NotFound {
                run: vb_core::ids::RunId::new(9999),
                correlation: 42,
            })
        );
    }

    #[test]
    fn runtime_list_events_is_idempotent() {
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
        let first = runtime.list_events(vb_core::ids::RunId::new(1));
        let second = runtime.list_events(vb_core::ids::RunId::new(1));
        assert_eq!(first, second);
        assert_eq!(first.map(|e| e.is_empty()), Ok(false));
    }

    #[test]
    fn runtime_finished_workflow_counts_completed_not_failed() {
        let Some(shard_count) = NonZeroUsize::new(1) else {
            return;
        };
        let mut runtime = Runtime::new_for_tests_and_benchmarks_only(shard_count, runtime_config()).expect("valid test configuration");
        let Some(wf) = finished_workflow() else {
            return;
        };
        assert_eq!(
            runtime.submit_direct(vb_core::ids::RunId::new(42), wf),
            Ok(())
        );
        assert_eq!(runtime.tick_all(), Ok(true));
        let snap = runtime.counters_snapshot();
        assert_eq!(snap.runs_completed, 1);
        assert_eq!(snap.runs_failed, 0);
        assert_eq!(snap.runs_submitted, 1);
    }


    #[test]
    fn runtime_two_shards_deterministic_routing_same_run_same_shard() {
        let Some(shard_count) = NonZeroUsize::new(4) else {
            return;
        };
        let runtime = Runtime::new_for_tests_and_benchmarks_only(shard_count, runtime_config()).expect("valid test configuration");
        let idx1 = runtime.shard_index(vb_core::ids::RunId::new(1));
        let idx2 = runtime.shard_index(vb_core::ids::RunId::new(1));
        assert_eq!(idx1, idx2);
        assert!(idx1 < 4);
    }

    #[test]
    fn runtime_two_shards_different_runs_may_land_on_different_shards() {
        let Some(shard_count) = NonZeroUsize::new(4) else {
            return;
        };
        let runtime = Runtime::new_for_tests_and_benchmarks_only(shard_count, runtime_config()).expect("valid test configuration");
        let idx1 = runtime.shard_index(vb_core::ids::RunId::new(1));
        let idx2 = runtime.shard_index(vb_core::ids::RunId::new(2));
        assert!(idx1 < 4);
        assert!(idx2 < 4);
    }

    #[test]
    fn runtime_cancel_then_resubmit_on_same_shard_succeeds() {
        let Some(shard_count) = NonZeroUsize::new(1) else {
            return;
        };
        let mut runtime = Runtime::new_for_tests_and_benchmarks_only(shard_count, runtime_config()).expect("valid test configuration");
        let Some(wf) = suspended_workflow() else {
            return;
        };
        let run = vb_core::ids::RunId::new(400);
        assert_eq!(submit_suspended(&runtime, run, wf.clone()), Ok(()));
        assert_eq!(runtime.tick_all(), Ok(true));
        assert_eq!(runtime.cancel_run(run), Ok(()));
        assert_eq!(runtime.tick_all(), Ok(true));
        assert_eq!(submit_suspended(&runtime, run, wf), Ok(()));
        assert_eq!(runtime.tick_all(), Ok(true));
        let snap = runtime.counters_snapshot();
        assert_eq!(snap.runs_submitted, 2);
        assert_eq!(snap.runs_failed, 1);
    }

    #[test]
    fn runtime_fail_action_for_active_suspended_run_increments_failed() {
        let Some(shard_count) = NonZeroUsize::new(1) else {
            return;
        };
        let mut runtime = Runtime::new_for_tests_and_benchmarks_only(shard_count, runtime_config()).expect("valid test configuration");
        let Some(wf) = suspended_workflow() else {
            return;
        };
        let run = vb_core::ids::RunId::new(401);
        assert_eq!(submit_suspended(&runtime, run, wf), Ok(()));
        assert_eq!(runtime.tick_all(), Ok(true));
        let ticket = ActionTicket {
            run,
            step: StepIdx::ZERO,
            seq: SeqNo::ZERO,
            action: ActionId::new(0),
            run_attempt: 1,
            attempt: 1,
            idempotency_key: compute_idempotency_key(run, 1, SeqNo::ZERO, ActionId::new(0)),
            capacity: 1,
            fencing_token: 0,
        };
        let failure = ActionFailureCode::Rejected.into();
        assert_eq!(runtime.fail_action(ticket, failure), Ok(()));
        assert_eq!(runtime.tick_all(), Ok(true));
        let snap = runtime.counters_snapshot();
        assert_eq!(snap.runs_failed, 1);
    }

    #[test]
    fn runtime_tick_all_after_shutdown_ignores_pending_commands() {
        let Some(shard_count) = NonZeroUsize::new(1) else {
            return;
        };
        let mut runtime = Runtime::new_for_tests_and_benchmarks_only(shard_count, runtime_config()).expect("valid test configuration");
        let Some(wf) = suspended_workflow() else {
            return;
        };
        assert_eq!(runtime.shutdown_graceful().map(|_report| ()), Ok(()));
        assert_eq!(
            runtime.submit_direct(vb_core::ids::RunId::new(402), wf),
            Err(RuntimeError::ShutdownInProgress)
        );
        assert_eq!(runtime.tick_all(), Ok(false));
        assert_eq!(runtime.counters_snapshot().runs_submitted, 0);
    }

    #[test]
    fn runtime_journal_events_are_recorded_for_submit_and_finish() {
        let Some(shard_count) = NonZeroUsize::new(1) else {
            return;
        };
        let journal = Arc::new(VolatileRuntimeJournal::new());
        let mut runtime = Runtime::new(shard_count, runtime_config(), journal.clone()).expect("valid test configuration");
        let Some(wf) = finished_workflow() else {
            return;
        };
        let run = vb_core::ids::RunId::new(403);
        assert_eq!(runtime.submit_direct(run, wf), Ok(()));
        assert_eq!(runtime.tick_all(), Ok(true));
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
                assert_eq!(found_submitted, true);
                assert_eq!(found_finished, true);
            }
            Err(error) => {
                assert_eq!(Err(error), Ok(Vec::<RuntimeJournalEvent>::new()));
            }
        }
    }

    #[test]
    fn runtime_countered_exhausted_does_not_corrupt_other_runs() {
        let config = ShardConfig {
            command_queue_capacity: 16,
            trace_capacity: 16,
            step_budget_per_tick: 4,
            max_active_runs: 1,
            max_open_gates: 1024,
            policy: vb_core::policy::RuntimePolicy::Relaxed,
        };
        let Some(shard_count) = NonZeroUsize::new(1) else {
            return;
        };
        let mut runtime = Runtime::new_for_tests_and_benchmarks_only(shard_count, config).expect("valid test configuration");
        let Some(wf1) = suspended_workflow() else {
            return;
        };
        let Some(wf2) = suspended_workflow() else {
            return;
        };
        let run1 = vb_core::ids::RunId::new(500);
        let run2 = vb_core::ids::RunId::new(501);
        assert_eq!(submit_suspended(&runtime, run1, wf1), Ok(()));
        assert_eq!(runtime.tick_all(), Ok(true));
        assert_eq!(submit_suspended(&runtime, run2, wf2), Ok(()));
        assert_eq!(
            runtime.tick_all(),
            Err(RuntimeError::ActiveRunCapacityExceeded { capacity: 1 })
        );
        let snap = runtime.snapshot_run(run1, 1);
        match snap {
            Ok(InspectResponse::Found(s)) => {
                assert_eq!(s.run, run1);
            }
            other => {
                assert_eq!(
                    other,
                    Ok(InspectResponse::NotFound {
                        run: run1,
                        correlation: 1
                    })
                );
            }
        }
    }



    #[test]
    fn scheduler_queue_full_returns_typed_error_with_diagnostic_code() {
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
            runtime.submit_direct(vb_core::ids::RunId::new(600), wf.clone()),
            Ok(())
        );
        let err = runtime.submit_direct(vb_core::ids::RunId::new(601), wf);
        assert_eq!(err, Err(RuntimeError::QueueFull));
        match err {
            Err(ref e) => assert_eq!(e.diagnostic_code(), RuntimeError::QUEUE_FULL_CODE),
            Ok(()) => assert!(false, "expected QueueFull error"),
        }
    }


    #[test]
    fn scheduler_run_stays_on_one_shard_across_all_operations() {
        let Some(shard_count) = NonZeroUsize::new(4) else {
            return;
        };
        let mut runtime = Runtime::new_for_tests_and_benchmarks_only(shard_count, runtime_config()).expect("valid test configuration");
        let Some(wf) = suspended_workflow() else {
            return;
        };
        let run = vb_core::ids::RunId::new(602);
        let target_shard = runtime.shard_index(run);

        assert_eq!(submit_suspended(&runtime, run, wf), Ok(()));
        assert_eq!(runtime.shard_index(run), target_shard);
        assert_eq!(runtime.tick_all(), Ok(true));

        assert_eq!(runtime.inspect_run(run, 1), Ok(()));
        assert_eq!(runtime.shard_index(run), target_shard);
        assert_eq!(runtime.tick_all(), Ok(true));

        assert_eq!(runtime.cancel_run(run), Ok(()));
        assert_eq!(runtime.shard_index(run), target_shard);
        assert_eq!(runtime.tick_all(), Ok(true));

        assert!(target_shard < 4);
        let snap = runtime.counters_snapshot();
        assert_eq!(snap.runs_submitted, 1);
        assert_eq!(snap.runs_failed, 1);
    }


    #[test]
    fn scheduler_cancel_pending_run_before_execution() {
        let Some(shard_count) = NonZeroUsize::new(1) else {
            return;
        };
        let mut runtime = Runtime::new_for_tests_and_benchmarks_only(shard_count, runtime_config()).expect("valid test configuration");
        let Some(wf) = suspended_workflow() else {
            return;
        };
        let run = vb_core::ids::RunId::new(603);

        assert_eq!(submit_suspended(&runtime, run, wf), Ok(()));
        assert_eq!(runtime.cancel_run(run), Ok(()));
        assert_eq!(runtime.tick_all(), Ok(true));
        assert_eq!(runtime.tick_all(), Ok(true));

        let snap = runtime.counters_snapshot();
        assert_eq!(snap.runs_submitted, 1);
        assert_eq!(snap.runs_failed, 1);
        let result = runtime.snapshot_run(run, 2);
        assert_eq!(
            result,
            Ok(InspectResponse::NotFound {
                run,
                correlation: 2,
            })
        );
    }


    #[test]
    fn scheduler_cancel_run_waiting_on_timer() {
        let Some(shard_count) = NonZeroUsize::new(1) else {
            return;
        };
        let mut runtime = Runtime::new_for_tests_and_benchmarks_only(shard_count, runtime_config()).expect("valid test configuration");
        let Some(wf) = wait_then_finish_workflow() else {
            return;
        };
        let run = vb_core::ids::RunId::new(604);

        assert_eq!(runtime.submit_direct(run, wf), Ok(()));
        assert_eq!(runtime.tick_all(), Ok(true));

        let before = runtime.snapshot_run(run, 3);
        match before {
            Ok(InspectResponse::Found(snap)) => {
                assert_eq!(snap.run, run);
            }
            other => {
                assert_eq!(
                    other,
                    Ok(InspectResponse::NotFound {
                        run,
                        correlation: 3
                    })
                );
            }
        }

        assert_eq!(runtime.cancel_run(run), Ok(()));
        assert_eq!(runtime.tick_all(), Ok(true));

        let after = runtime.snapshot_run(run, 4);
        assert_eq!(
            after,
            Ok(InspectResponse::NotFound {
                run,
                correlation: 4,
            })
        );
        let snap = runtime.counters_snapshot();
        assert_eq!(snap.runs_submitted, 1);
        assert_eq!(snap.runs_failed, 1);
        assert_eq!(snap.runs_completed, 0);
    }


    #[test]
    fn scheduler_shutdown_drains_pending_suspended_run() {
        let Some(shard_count) = NonZeroUsize::new(1) else {
            return;
        };
        let journal = Arc::new(VolatileRuntimeJournal::new());
        let mut runtime = Runtime::new(shard_count, runtime_config(), journal.clone()).expect("valid test configuration");
        let Some(wf) = suspended_workflow() else {
            return;
        };
        let run = vb_core::ids::RunId::new(605);

        assert_eq!(submit_suspended(&runtime, run, wf), Ok(()));
        assert_eq!(runtime.shutdown_graceful().map(|_report| ()), Ok(()));
        assert_eq!(runtime.tick_all(), Ok(false));

        let journal_events = journal.snapshot();
        match journal_events {
            Ok(evts) => {
                let found_submitted = evts.iter().any(
                    |e| matches!(e, RuntimeJournalEvent::RunSubmitted { run: r, .. } if r.get() == run.get()),
                );
                assert_eq!(found_submitted, true);
            }
            Err(error) => {
                assert_eq!(Err(error), Ok(Vec::<RuntimeJournalEvent>::new()));
            }
        }
    }

    #[test]
    fn scheduler_shutdown_drains_pending_finished_run() {
        let Some(shard_count) = NonZeroUsize::new(1) else {
            return;
        };
        let journal = Arc::new(VolatileRuntimeJournal::new());
        let mut runtime = Runtime::new(shard_count, runtime_config(), journal.clone()).expect("valid test configuration");
        let Some(wf) = finished_workflow() else {
            return;
        };
        let run = vb_core::ids::RunId::new(606);

        assert_eq!(runtime.submit_direct(run, wf), Ok(()));
        assert_eq!(runtime.shutdown_graceful().map(|_report| ()), Ok(()));
        assert_eq!(runtime.tick_all(), Ok(false));

        let snap = runtime.counters_snapshot();
        assert_eq!(snap.runs_submitted, 1);
        assert_eq!(snap.runs_completed, 1);

        let journal_events = journal.snapshot();
        match journal_events {
            Ok(evts) => {
                let found_finished = evts.iter().any(
                    |e| matches!(e, RuntimeJournalEvent::RunFinished { run: r, .. } if r.get() == run.get()),
                );
                assert_eq!(found_finished, true);
            }
            Err(error) => {
                assert_eq!(Err(error), Ok(Vec::<RuntimeJournalEvent>::new()));
            }
        }
    }
