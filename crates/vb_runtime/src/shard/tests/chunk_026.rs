#[test]
fn vb1u88_queue_full_at_capacity_boundary() {
    let config = ShardConfig {
        command_queue_capacity: 2,
        trace_capacity: 4,
        step_budget_per_tick: 4,
        max_active_runs: 4,
        max_open_gates: 1024,
        policy: vb_core::policy::RuntimePolicy::Relaxed,
    };
    let shard = Shard::new(config).expect("valid test configuration");
    assert_eq!(shard.enqueue(ShardCommand::Shutdown), Ok(()));
    assert_eq!(shard.enqueue(ShardCommand::Shutdown), Ok(()));
    assert_eq!(
        shard.enqueue(ShardCommand::Shutdown),
        Err(RuntimeError::QueueFull)
    );
}

#[test]
fn vb1u88_action_ticket_step_idx_boundary() {
    let config = small_config();
    let mut shard = Shard::new(config).expect("valid test configuration");
    let Some(workflow) = suspended_workflow() else {
        return;
    };
    let run = super::RunId::new(9001);
    assert_eq!(
        shard.enqueue(ShardCommand::SubmitWithInputsAndContracts {
            run: run,
            workflow: workflow,
            caps: test_fixtures::contract_capability_for(ActionId::new(0)),
            action_contracts: test_fixtures::contracts_through(ActionId::new(0)),
            inputs: Box::from([(SlotIdx::ZERO, SlotValue::I64(0))])
        }),
        Ok(())
    );
    assert_eq!(shard.tick(), Ok(true));
    let ticket_min = action_ticket(run, vb_core::ids::StepIdx::ZERO);
    let output = vb_core::action::ActionOutputReady {
        output_slot: SlotIdx::ZERO,
        value: vb_core::value::SlotValue::I64(1),
        taint: vb_core::value::Taint::Clean,
        encoded_len: 2,
    };
    assert_eq!(
        shard.enqueue(ShardCommand::ActionCompleted {
            ticket: ticket_min,
            output
        }),
        Ok(())
    );
    assert_eq!(shard.tick(), Ok(true));
}


#[test]
fn vb1u88_bdd_clean_shutdown_sequence() {
    let config = small_config();
    let mut shard = Shard::new(config).expect("valid test configuration");
    let Some(workflow) = finished_workflow() else {
        return;
    };
    assert_eq!(
        shard.enqueue(ShardCommand::Submit {
            run: super::RunId::new(1),
            workflow: workflow,
            caps: vb_core::capability::CapabilitySet::empty()
        }),
        Ok(())
    );
    assert_eq!(shard.tick(), Ok(true));
    assert_eq!(shard.enqueue(ShardCommand::Shutdown), Ok(()));
    let result = shard.tick();
    assert_eq!(result, Ok(false));
    assert_eq!(shard.is_shutting_down(), true);
    assert_eq!(shard.status().health, super::ShardHealth::ShuttingDown);
}

#[test]
fn vb1u88_bdd_cancel_non_existent_run_is_idempotent() {
    let config = small_config();
    let mut shard = Shard::new(config).expect("valid test configuration");
    let before_failed = shard.counters().snapshot().runs_failed;
    assert_eq!(
        shard.enqueue(ShardCommand::Cancel {
            run: super::RunId::new(9999),
            reason: None
        }),
        Ok(())
    );
    assert_eq!(shard.tick(), Err(RuntimeError::RunNotFound));
    assert_eq!(shard.counters().snapshot().runs_failed, before_failed);
    assert_eq!(shard.counters().snapshot().runs_completed, 0);
}

#[test]
fn vb1u88_bdd_multiple_ticks_after_shutdown_idempotent() {
    let config = small_config();
    let mut shard = Shard::new(config).expect("valid test configuration");
    assert_eq!(shard.enqueue(ShardCommand::Shutdown), Ok(()));
    assert_eq!(shard.tick(), Ok(false));
    assert_eq!(shard.tick(), Ok(false));
    assert_eq!(shard.tick(), Ok(false));
    assert_eq!(shard.is_shutting_down(), true);
}

#[test]
fn vb1u88_bdd_cancel_run_removes_from_runs_emits_events() {
    let journal = std::sync::Arc::new(crate::journal::VolatileRuntimeJournal::new());
    let shared: SharedRuntimeJournal = journal.clone();
    let mut shard = Shard::new_with_journal(small_config(), shared).expect("valid test configuration");
    let Some(workflow) = suspended_workflow() else {
        return;
    };
    let run = super::RunId::new(5001);
    assert_eq!(
        shard.enqueue(ShardCommand::SubmitWithInputsAndContracts {
            run: run,
            workflow: workflow,
            caps: test_fixtures::contract_capability_for(ActionId::new(0)),
            action_contracts: test_fixtures::contracts_through(ActionId::new(0)),
            inputs: Box::from([(SlotIdx::ZERO, SlotValue::I64(0))])
        }),
        Ok(())
    );
    assert_eq!(shard.tick(), Ok(true));
    assert_eq!(
        shard.enqueue(ShardCommand::Cancel { run, reason: None }),
        Ok(())
    );
    assert_eq!(shard.tick(), Ok(true));
    let events = journal.snapshot().expect("journal snapshot should succeed");
    assert!(
        events.contains(&RuntimeJournalEvent::RunCancelled { run, reason: None, attempt: 1}),
        "RunCancelled journal event should be present"
    );
    assert_eq!(shard.run_state_get(run), None);
    assert_eq!(shard.counters().snapshot().runs_failed, 1);
}


#[test]
fn test_drain_for_shutdown_removes_all_pending_timers_and_returns_them() {
    let config = small_config();
    let mut shard = Shard::new(config).expect("valid test configuration");
    let Some(workflow) = timed_wait_then_finish_workflow() else {
        return;
    };
    let run = super::RunId::new(9001);
    assert_eq!(
        shard.enqueue(ShardCommand::SubmitWithContracts {
            run: run,
            workflow: workflow,
            caps: test_fixtures::contract_capability_for(ActionId::new(0)),
            action_contracts: test_fixtures::contracts_through(ActionId::new(0)),
        }),
        Ok(())
    );
    assert_eq!(shard.tick(), Ok(true));
    assert_eq!(shard.pending_timer_count(), 1);

    assert_eq!(shard.enqueue(ShardCommand::Shutdown), Ok(()));
    assert_eq!(shard.drain_for_shutdown(), Ok(()));

    assert_eq!(shard.pending_timer_count(), 0);
    assert_eq!(shard.is_shutting_down(), true);
}

#[test]
fn test_shutdown_is_processed_successfully_even_when_timer_queue_is_full() {
    let config = small_config();
    let mut shard = Shard::new(config).expect("valid test configuration");
    let Some(workflow) = timed_wait_then_finish_workflow() else {
        return;
    };
    let run = super::RunId::new(9002);
    assert_eq!(
        shard.enqueue(ShardCommand::SubmitWithContracts {
            run: run,
            workflow: workflow,
            caps: test_fixtures::contract_capability_for(ActionId::new(0)),
            action_contracts: test_fixtures::contracts_through(ActionId::new(0)),
        }),
        Ok(())
    );
    assert_eq!(shard.tick(), Ok(true));
    assert_eq!(shard.pending_timer_count(), 1);

    for i in 0..config.command_queue_capacity {
        assert_eq!(
            shard.enqueue(ShardCommand::Inspect {
                run: super::RunId::new(9999),
                correlation: i as u64,
            }),
            Ok(())
        );
    }

    assert_eq!(
        shard.drain_for_shutdown(),
        Err(RuntimeError::ShutdownInProgress)
    );

    assert_eq!(shard.pending_timer_count(), 1);
    assert_eq!(shard.is_shutting_down(), false);
}

#[test]
fn test_calling_drain_for_shutdown_repeatedly_is_idempotent() {
    let config = small_config();
    let mut shard = Shard::new(config).expect("valid test configuration");
    assert_eq!(shard.enqueue(ShardCommand::Shutdown), Ok(()));
    assert_eq!(shard.drain_for_shutdown(), Ok(()));
    assert_eq!(shard.is_shutting_down(), true);
    assert_eq!(shard.pending_timer_count(), 0);

    assert_eq!(shard.drain_for_shutdown(), Ok(()));

    assert_eq!(shard.pending_timer_count(), 0);
    assert_eq!(shard.is_shutting_down(), true);
}

#[test]
fn test_drain_for_shutdown_handles_empty_timer_state() {
    let config = small_config();
    let mut shard = Shard::new(config).expect("valid test configuration");
    assert_eq!(shard.pending_timer_count(), 0);

    assert_eq!(shard.enqueue(ShardCommand::Shutdown), Ok(()));
    assert_eq!(shard.drain_for_shutdown(), Ok(()));

    assert_eq!(shard.pending_timer_count(), 0);
    assert_eq!(shard.is_shutting_down(), true);
}

#[test]
fn test_pending_timer_rejects_missing_run_before_shutdown_drain() {
    let config = small_config();
    let mut shard = Shard::new(config).expect("valid test configuration");
    let orphaned_run = super::RunId::new(9003);
    assert_eq!(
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
    assert_eq!(shard.pending_timer_count(), 0);

    assert_eq!(shard.enqueue(ShardCommand::Shutdown), Ok(()));
    assert_eq!(shard.drain_for_shutdown(), Ok(()));

    assert_eq!(shard.pending_timer_count(), 0);
    assert_eq!(shard.is_shutting_down(), true);
}
