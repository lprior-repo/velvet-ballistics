#[test]
fn vb1u88_queue_full_at_capacity_boundary() -> proptest::test_runner::TestCaseResult {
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
fn vb1u88_action_ticket_step_idx_boundary() -> proptest::test_runner::TestCaseResult {
    let config = small_config();
    let mut shard = Shard::new(config)?;
    let Some(workflow) = suspended_workflow() else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let run = super::RunId::new(9001);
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
    let ticket_min = action_ticket(run, vb_core::ids::StepIdx::ZERO);
    let output = vb_core::action::ActionOutputReady {
        output_slot: SlotIdx::ZERO,
        value: vb_core::value::SlotValue::I64(1),
        taint: vb_core::value::Taint::Clean,
        encoded_len: 2,
    };
    proptest::prop_assert_eq!(
        shard.enqueue(ShardCommand::ActionCompleted {
            ticket: ticket_min,
            output
        }),
        Ok(())
    );
    proptest::prop_assert_eq!(shard.tick(), Ok(true));
    Ok(())
}

#[test]
fn vb1u88_bdd_clean_shutdown_sequence() -> proptest::test_runner::TestCaseResult {
    let config = small_config();
    let mut shard = Shard::new(config)?;
    let Some(workflow) = finished_workflow() else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    proptest::prop_assert_eq!(
        shard.enqueue(ShardCommand::Submit {
            run: super::RunId::new(1),
            workflow,
            caps: vb_core::capability::CapabilitySet::empty()
        }),
        Ok(())
    );
    proptest::prop_assert_eq!(shard.tick(), Ok(true));
    proptest::prop_assert_eq!(shard.enqueue(ShardCommand::Shutdown), Ok(()));
    let result = shard.tick();
    proptest::prop_assert_eq!(result, Ok(false));
    proptest::prop_assert_eq!(shard.is_shutting_down(), true);
    proptest::prop_assert_eq!(shard.status().health, super::ShardHealth::ShuttingDown);
    Ok(())
}

#[test]
fn vb1u88_bdd_cancel_non_existent_run_is_idempotent() -> proptest::test_runner::TestCaseResult {
    let config = small_config();
    let mut shard = Shard::new(config)?;
    let before_failed = shard.counters().snapshot().runs_failed;
    proptest::prop_assert_eq!(
        shard.enqueue(ShardCommand::Cancel {
            run: super::RunId::new(9999),
            reason: None
        }),
        Ok(())
    );
    proptest::prop_assert_eq!(shard.tick(), Err(RuntimeError::RunNotFound));
    proptest::prop_assert_eq!(shard.counters().snapshot().runs_failed, before_failed);
    proptest::prop_assert_eq!(shard.counters().snapshot().runs_completed, 0);
    Ok(())
}

#[test]
fn vb1u88_bdd_multiple_ticks_after_shutdown_idempotent() -> proptest::test_runner::TestCaseResult {
    let config = small_config();
    let mut shard = Shard::new(config)?;
    proptest::prop_assert_eq!(shard.enqueue(ShardCommand::Shutdown), Ok(()));
    proptest::prop_assert_eq!(shard.tick(), Ok(false));
    proptest::prop_assert_eq!(shard.tick(), Ok(false));
    proptest::prop_assert_eq!(shard.tick(), Ok(false));
    proptest::prop_assert_eq!(shard.is_shutting_down(), true);
    Ok(())
}

#[test]
fn vb1u88_bdd_cancel_run_removes_from_runs_emits_events() -> proptest::test_runner::TestCaseResult {
    let journal = std::sync::Arc::new(crate::journal::VolatileRuntimeJournal::new());
    let shared: SharedRuntimeJournal = journal.clone();
    let mut shard = Shard::new_with_journal(small_config(), shared)?;
    let Some(workflow) = suspended_workflow() else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let run = super::RunId::new(5001);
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
        shard.enqueue(ShardCommand::Cancel { run, reason: None }),
        Ok(())
    );
    proptest::prop_assert_eq!(shard.tick(), Ok(true));
    let events = journal.snapshot()?;
    proptest::prop_assert!(
        events.contains(&RuntimeJournalEvent::RunCancelled {
            run,
            reason: None,
            attempt: 1
        }),
        "RunCancelled journal event should be present"
    );
    proptest::prop_assert_eq!(shard.run_state_get(run), None);
    proptest::prop_assert_eq!(shard.counters().snapshot().runs_failed, 1);
    Ok(())
}

#[test]
fn test_drain_for_shutdown_removes_all_pending_timers_and_returns_them()
-> proptest::test_runner::TestCaseResult {
    let config = small_config();
    let mut shard = Shard::new(config)?;
    let Some(workflow) = timed_wait_then_finish_workflow() else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let run = super::RunId::new(9001);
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

    proptest::prop_assert_eq!(shard.enqueue(ShardCommand::Shutdown), Ok(()));
    proptest::prop_assert_eq!(shard.drain_for_shutdown(), Ok(()));

    proptest::prop_assert_eq!(shard.pending_timer_count(), 0);
    proptest::prop_assert_eq!(shard.is_shutting_down(), true);
    Ok(())
}

#[test]
fn test_shutdown_is_processed_successfully_even_when_timer_queue_is_full()
-> proptest::test_runner::TestCaseResult {
    let config = small_config();
    let mut shard = Shard::new(config)?;
    let Some(workflow) = timed_wait_then_finish_workflow() else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let run = super::RunId::new(9002);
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

    for i in 0..config.command_queue_capacity {
        proptest::prop_assert_eq!(
            shard.enqueue(ShardCommand::Inspect {
                run: super::RunId::new(9999),
                correlation: i as u64,
            }),
            Ok(())
        );
    }

    proptest::prop_assert_eq!(
        shard.drain_for_shutdown(),
        Err(RuntimeError::ShutdownInProgress)
    );

    proptest::prop_assert_eq!(shard.pending_timer_count(), 1);
    proptest::prop_assert_eq!(shard.is_shutting_down(), false);
    Ok(())
}

#[test]
fn test_calling_drain_for_shutdown_repeatedly_is_idempotent()
-> proptest::test_runner::TestCaseResult {
    let config = small_config();
    let mut shard = Shard::new(config)?;
    proptest::prop_assert_eq!(shard.enqueue(ShardCommand::Shutdown), Ok(()));
    proptest::prop_assert_eq!(shard.drain_for_shutdown(), Ok(()));
    proptest::prop_assert_eq!(shard.is_shutting_down(), true);
    proptest::prop_assert_eq!(shard.pending_timer_count(), 0);

    proptest::prop_assert_eq!(shard.drain_for_shutdown(), Ok(()));

    proptest::prop_assert_eq!(shard.pending_timer_count(), 0);
    proptest::prop_assert_eq!(shard.is_shutting_down(), true);
    Ok(())
}

#[test]
fn test_drain_for_shutdown_handles_empty_timer_state() -> proptest::test_runner::TestCaseResult {
    let config = small_config();
    let mut shard = Shard::new(config)?;
    proptest::prop_assert_eq!(shard.pending_timer_count(), 0);

    proptest::prop_assert_eq!(shard.enqueue(ShardCommand::Shutdown), Ok(()));
    proptest::prop_assert_eq!(shard.drain_for_shutdown(), Ok(()));

    proptest::prop_assert_eq!(shard.pending_timer_count(), 0);
    proptest::prop_assert_eq!(shard.is_shutting_down(), true);
    Ok(())
}

#[test]
fn test_pending_timer_rejects_missing_run_before_shutdown_drain()
-> proptest::test_runner::TestCaseResult {
    let config = small_config();
    let mut shard = Shard::new(config)?;
    let orphaned_run = super::RunId::new(9003);
    proptest::prop_assert_eq!(
        shard.pending_timer_insert(
            orphaned_run,
            PendingTimer {
                step: vb_core::ids::StepIdx::new(1),
                kind: PendingTimerKind::Wait,
                generation: 1,
                deadline: std::time::Instant::now(),
            },
        ),
        Err(RuntimeError::RunNotFound)
    );
    proptest::prop_assert_eq!(shard.pending_timer_count(), 0);

    proptest::prop_assert_eq!(shard.enqueue(ShardCommand::Shutdown), Ok(()));
    proptest::prop_assert_eq!(shard.drain_for_shutdown(), Ok(()));

    proptest::prop_assert_eq!(shard.pending_timer_count(), 0);
    proptest::prop_assert_eq!(shard.is_shutting_down(), true);
    Ok(())
}
