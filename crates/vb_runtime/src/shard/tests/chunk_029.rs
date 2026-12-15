#[test]
fn runtime_timer_fired_returns_invalid_timer_fire_when_old_replaced_timer_event_arrives()
-> proptest::test_runner::TestCaseResult {
    let config = small_config();
    let mut shard = Shard::new(config)?;
    let Some(workflow) = timed_wait_then_finish_workflow() else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "timed_wait_then_finish_workflow fixture must compile for stale replacement test",
        ));
    };
    let run = super::RunId::new(7_106);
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
    let old_timer = match shard.pending_timer_get(run) {
        Some(timer) => timer,
        None => {
            return Err(proptest::test_runner::TestCaseError::fail(
                "timed wait must register one pending timer before replacement",
            ));
        }
    };
    let stale_command = ShardCommand::TimerFired {
        run,
        generation: old_timer.generation,
        deadline: old_timer.deadline,
        kind: old_timer.kind,
    };
    let replacement_timer = super::types::PendingTimer {
        step: vb_core::ids::StepIdx::new(99),
        kind: PendingTimerKind::Ask,
        generation: old_timer.generation.saturating_add(1),
        deadline: std::time::Instant::now(),
    };
    proptest::prop_assert_ne!(old_timer, replacement_timer);
    proptest::prop_assert_eq!(
        shard.pending_timer_insert(run, replacement_timer),
        Ok(Some(old_timer))
    );
    let after_replacement_pending = shard.pending_timer_clone();
    proptest::prop_assert_eq!(after_replacement_pending.len(), 1);
    proptest::prop_assert_eq!(
        after_replacement_pending.get(&run).copied(),
        Some(replacement_timer)
    );

    proptest::prop_assert_eq!(shard.enqueue(stale_command), Ok(()));

    proptest::prop_assert_eq!(shard.tick(), Err(RuntimeError::InvalidTimerFire));
    proptest::prop_assert_eq!(shard.pending_timer_clone(), after_replacement_pending);
    proptest::prop_assert_eq!(shard.counters().snapshot().runs_completed, 0);
    Ok(())
}

#[test]
fn runtime_run_only_timer_fired_fails_closed_without_consuming_live_timer()
-> proptest::test_runner::TestCaseResult {
    let Some(shard_count) = std::num::NonZeroUsize::new(1) else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let mut runtime =
        crate::runtime::Runtime::new_for_tests_and_benchmarks_only(shard_count, small_config())?;
    let Some(workflow) = timed_wait_then_finish_workflow() else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "timed_wait_then_finish_workflow fixture must compile for runtime legacy test",
        ));
    };
    let run = super::RunId::new(7_206);
    proptest::prop_assert_eq!(runtime.submit_direct(run, workflow), Ok(()));
    proptest::prop_assert_eq!(runtime.tick_all(), Ok(true));
    let captured = match runtime.capture_timer_entry(run) {
        Ok(entry) => entry,
        Err(error) => {
            return Err(proptest::test_runner::TestCaseError::fail(format!(
                "timer authority capture failed: {error}"
            )));
        }
    };
    std::thread::sleep(
        captured
            .deadline
            .saturating_duration_since(std::time::Instant::now()),
    );

    proptest::prop_assert_eq!(
        runtime.timer_fired(run),
        Err(RuntimeError::InvalidTimerFire)
    );

    proptest::prop_assert_eq!(runtime.timer_entry_fired(captured), Ok(()));
    proptest::prop_assert_eq!(runtime.tick_all(), Ok(true));
    proptest::prop_assert_eq!(runtime.counters_snapshot().runs_completed, 1);
    Ok(())
}

#[test]
fn runtime_timer_fired_returns_invalid_timer_fire_when_cancelled_timer_event_arrives()
-> proptest::test_runner::TestCaseResult {
    let config = small_config();
    let mut shard = Shard::new(config)?;
    let Some(workflow) = timed_wait_then_finish_workflow() else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "timed_wait_then_finish_workflow fixture must compile for stale cancel test",
        ));
    };
    let run = super::RunId::new(7_107);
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
    let active_timer = match shard.pending_timer_get(run) {
        Some(timer) => timer,
        None => {
            return Err(proptest::test_runner::TestCaseError::fail(
                "timed wait must register one pending timer before cancel",
            ));
        }
    };
    let stale_command = ShardCommand::TimerFired {
        run,
        generation: active_timer.generation,
        deadline: active_timer.deadline,
        kind: active_timer.kind,
    };
    proptest::prop_assert_eq!(
        shard.enqueue(ShardCommand::Cancel { run, reason: None }),
        Ok(())
    );
    proptest::prop_assert_eq!(shard.tick(), Ok(true));
    proptest::prop_assert_eq!(shard.pending_timer_count(), 0);

    proptest::prop_assert_eq!(shard.enqueue(stale_command), Ok(()));

    proptest::prop_assert_eq!(shard.tick(), Err(RuntimeError::InvalidTimerFire));
    proptest::prop_assert_eq!(shard.pending_timer_count(), 0);
    proptest::prop_assert_eq!(shard.pending_timer_get(run), None);
    proptest::prop_assert_eq!(active_timer.kind, PendingTimerKind::Wait);
    proptest::prop_assert_eq!(shard.counters().snapshot().runs_completed, 0);
    Ok(())
}

#[test]
fn runtime_timer_fired_returns_invalid_timer_fire_when_terminal_timer_event_arrives()
-> proptest::test_runner::TestCaseResult {
    let config = small_config();
    let mut shard = Shard::new(config)?;
    let Some(workflow) = timed_wait_then_finish_workflow() else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "timed_wait_then_finish_workflow fixture must compile for terminal stale test",
        ));
    };
    let run = super::RunId::new(7_108);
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
    let terminal_timer = match shard.pending_timer_get(run) {
        Some(timer) => timer,
        None => {
            return Err(proptest::test_runner::TestCaseError::fail(
                "timed wait must register one pending timer before valid fire",
            ));
        }
    };
    std::thread::sleep(
        terminal_timer
            .deadline
            .saturating_duration_since(std::time::Instant::now()),
    );
    let terminal_command = ShardCommand::TimerFired {
        run,
        generation: terminal_timer.generation,
        deadline: terminal_timer.deadline,
        kind: terminal_timer.kind,
    };
    proptest::prop_assert_eq!(shard.enqueue(terminal_command.clone()), Ok(()));
    proptest::prop_assert_eq!(shard.tick(), Ok(true));
    proptest::prop_assert_eq!(shard.pending_timer_count(), 0);
    proptest::prop_assert_eq!(shard.pending_timer_get(run), None);
    proptest::prop_assert_eq!(terminal_timer.kind, PendingTimerKind::Wait);
    proptest::prop_assert_eq!(shard.counters().snapshot().runs_completed, 1);

    proptest::prop_assert_eq!(shard.enqueue(terminal_command), Ok(()));

    proptest::prop_assert_eq!(shard.tick(), Err(RuntimeError::InvalidTimerFire));
    proptest::prop_assert_eq!(shard.pending_timer_count(), 0);
    proptest::prop_assert_eq!(shard.pending_timer_get(run), None);
    proptest::prop_assert_eq!(shard.counters().snapshot().runs_completed, 1);
    Ok(())
}

#[test]
fn timer_fired_command_exposes_generation_deadline_and_kind_authority_metadata()
-> proptest::test_runner::TestCaseResult {
    let run = super::RunId::new(7_109);
    let generation = 1_u64;
    let deadline = std::time::Instant::now();
    let kind = PendingTimerKind::Wait;
    let command = ShardCommand::TimerFired {
        run,
        generation,
        deadline,
        kind,
    };

    match command {
        ShardCommand::TimerFired {
            run: actual_run,
            generation: actual_generation,
            deadline: actual_deadline,
            kind: actual_kind,
        } => {
            proptest::prop_assert_eq!(actual_run, run);
            proptest::prop_assert_eq!(actual_generation, generation);
            proptest::prop_assert_eq!(actual_deadline, deadline);
            proptest::prop_assert_eq!(actual_kind, kind);
        }
        _ => {
            return Err(proptest::test_runner::TestCaseError::fail(
                "TimerFired command must remain pattern-matchable",
            ));
        }
    }
    Ok(())
}

#[test]
fn timer_wheel_fired_entry_carries_freshness_metadata_for_runtime_validation()
-> proptest::test_runner::TestCaseResult {
    let mut wheel = crate::shard::timer_wheel::TimerWheel::new();
    let deadline = std::time::Instant::now();
    let run = super::RunId::new(7_110);
    proptest::prop_assert_eq!(wheel.insert(run, deadline, PendingTimerKind::Wait), Ok(()));

    let fired = wheel.fire_expired(deadline);

    proptest::prop_assert_eq!(fired.len(), 1);
    let [entry] = fired.as_slice() else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "exactly one timer entry must fire for authority metadata check",
        ));
    };
    proptest::prop_assert_eq!(entry.run, run);
    proptest::prop_assert_eq!(entry.generation, 1_u64);
    proptest::prop_assert_eq!(entry.deadline, deadline);
    proptest::prop_assert_eq!(entry.kind, PendingTimerKind::Wait);
    Ok(())
}

#[test]
fn shard_pending_timer_generation_overflow_fails_closed_without_wrap()
-> proptest::test_runner::TestCaseResult {
    let config = small_config();
    let journal = std::sync::Arc::new(crate::journal::VolatileRuntimeJournal::new());
    let shared_journal: crate::journal::SharedRuntimeJournal = journal.clone();
    let mut shard = Shard::new_with_journal(config, shared_journal)?;
    let Some(workflow) = timed_wait_then_finish_workflow() else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "timed_wait_then_finish_workflow fixture must compile for overflow test",
        ));
    };
    let run = super::RunId::new(7_207);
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
    let Some(mut timer) = shard.pending_timer_get(run) else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "timed wait must register one pending timer before overflow test",
        ));
    };
    timer.generation = u64::MAX;
    proptest::prop_assert!(matches!(
        shard.pending_timer_insert(run, timer),
        Ok(Some(_))
    ));
    proptest::prop_assert_eq!(shard.checked_out_run_insert(run), Ok(()));
    let state_before = shard
        .run_state_get(run)
        .cloned()
        .ok_or_else(|| String::from("waiting run state must exist before checkout"))
        .map_err(proptest::test_runner::TestCaseError::fail)?;
    let sequence_before = shard.journal_sequence_for(run);
    let Some(state) = shard.run_state_remove(run) else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "waiting run state must check out for overflow test",
        ));
    };
    let events_before = journal.snapshot().map_err(|error| {
        proptest::test_runner::TestCaseError::fail(format!(
            "volatile journal snapshot failed: {error:?}"
        ))
    })?;

    proptest::prop_assert!(matches!(
        shard.await_timer(run, state, PendingTimerKind::Ask),
        Err(RuntimeError::InvalidTimerFire)
    ));

    proptest::prop_assert_eq!(shard.pending_timer_get(run), Some(timer));
    proptest::prop_assert_eq!(shard.run_state_contains(run), true);
    proptest::prop_assert_eq!(shard.run_state_get(run), Some(&state_before));
    proptest::prop_assert_eq!(shard.journal_sequence_for(run), sequence_before);
    proptest::prop_assert_eq!(
        journal
            .snapshot()
            .map_err(|error| proptest::test_runner::TestCaseError::fail(format!(
                "volatile journal snapshot failed: {error:?}"
            )))?,
        events_before
    );
    Ok(())
}

struct RejectTimerScheduledJournal {
    rejected_kind: PendingTimerKind,
    events: std::sync::Mutex<Vec<RuntimeJournalEvent>>,
}

impl RejectTimerScheduledJournal {
    fn shared(rejected_kind: PendingTimerKind) -> std::sync::Arc<Self> {
        std::sync::Arc::new(Self {
            rejected_kind,
            events: std::sync::Mutex::new(Vec::new()),
        })
    }

    fn snapshot(&self) -> crate::RuntimeResult<Vec<RuntimeJournalEvent>> {
        self.events
            .lock()
            .map(|events| events.clone())
            .map_err(|_| RuntimeError::JournalPoisoned)
    }
}

impl crate::journal::RuntimeJournal for RejectTimerScheduledJournal {
    fn durability_profile(&self) -> Option<vb_storage::DurabilityProfile> {
        Some(vb_storage::DurabilityProfile::Volatile)
    }

    fn append(&self, event: RuntimeJournalEvent) -> crate::RuntimeResult<()> {
        let reject_wait = matches!(event, RuntimeJournalEvent::WaitScheduled { .. })
            && self.rejected_kind == PendingTimerKind::Wait;
        let reject_ask = matches!(event, RuntimeJournalEvent::AskScheduled { .. })
            && self.rejected_kind == PendingTimerKind::Ask;
        if reject_wait || reject_ask {
            return Err(RuntimeError::from(vb_storage::JournalError::QueueFull));
        }
        self.events
            .lock()
            .map_err(|_| RuntimeError::JournalPoisoned)?
            .push(event);
        Ok(())
    }

    fn append_sequenced_batch(
        &self,
        events: &[RuntimeJournalEvent],
        _start_seq: vb_storage::EventSeq,
    ) -> crate::RuntimeResult<()> {
        if events.iter().any(|event| {
            (matches!(event, RuntimeJournalEvent::WaitScheduled { .. })
                && self.rejected_kind == PendingTimerKind::Wait)
                || (matches!(event, RuntimeJournalEvent::AskScheduled { .. })
                    && self.rejected_kind == PendingTimerKind::Ask)
        }) {
            return Err(RuntimeError::from(vb_storage::JournalError::QueueFull));
        }
        self.events
            .lock()
            .map_err(|_| RuntimeError::JournalPoisoned)?
            .extend(events.iter().cloned());
        Ok(())
    }

    fn probe(&self) -> crate::RuntimeResult<()> {
        Ok(())
    }
}

fn ask_timeout_only_workflow() -> Option<vb_core::workflow::CompiledWorkflow> {
    let set_prompt = vb_core::workflow::node(
        vb_core::ids::StepIdx::ZERO,
        CompiledNodeKind::SetConst {
            value: ConstIdx::new(0),
        },
        Some(SlotIdx::ZERO),
        Some(vb_core::ids::StepIdx::new(1)),
    );
    let set_timeout = vb_core::workflow::node(
        vb_core::ids::StepIdx::new(1),
        CompiledNodeKind::SetConst {
            value: ConstIdx::new(1),
        },
        Some(SlotIdx::new(1)),
        Some(vb_core::ids::StepIdx::new(2)),
    );
    let ask = vb_core::workflow::node(
        vb_core::ids::StepIdx::new(2),
        CompiledNodeKind::Ask {
            prompt: SlotIdx::ZERO,
            timeout_slot: Some(SlotIdx::new(1)).into(),
        },
        None,
        None,
    );
    let parts = WorkflowParts {
        semantic_source_identity: None,
        source_metadata: None,
        name: Box::from("ask_timeout_only"),
        digest: WorkflowDigest::from_bytes([9; 32]),
        nodes: Box::from([set_prompt, set_timeout, ask]),
        expressions: Box::from([]),
        accessors: Box::from([]),
        constants: Box::from([
            vb_core::value::ConstValue::Symbol(vb_core::ids::SymbolId::new(0)),
            vb_core::value::ConstValue::I64(10),
        ]),
        slot_count: 2,
        symbols_count: 1,
        entry: vb_core::ids::StepIdx::ZERO,
        step_names: Box::from([]),
        resource_contract: ResourceContract::DEFAULT,
        input_slots: Box::from([]),
    };
    vb_core::workflow::CompiledWorkflow::try_from_parts(parts).ok()
}

#[test]
fn runtime_ask_timer_append_failure_does_not_register_pending_timer()
-> proptest::test_runner::TestCaseResult {
    let journal = RejectTimerScheduledJournal::shared(PendingTimerKind::Ask);
    let shared: SharedRuntimeJournal = journal.clone();
    let mut shard = Shard::new_with_journal(small_config(), shared)?;
    let Some(workflow) = ask_timeout_only_workflow() else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "ask_timeout_only_workflow fixture must compile for append failure test",
        ));
    };
    let run = super::RunId::new(7_208);
    proptest::prop_assert_eq!(
        shard.enqueue(ShardCommand::SubmitWithContracts {
            run,
            workflow,
            caps: test_fixtures::contract_capability_for(ActionId::new(0)),
            action_contracts: test_fixtures::contracts_through(ActionId::new(0)),
        }),
        Ok(())
    );

    let result = shard.tick();
    proptest::prop_assert!(
        matches!(
            result,
            Err(RuntimeError::StorageJournalAppend { ref source })
                if matches!(source.as_ref(), vb_storage::JournalError::QueueFull)
        ),
        "expected StorageJournalAppend::QueueFull, got {result:?}, pending {:?}, events {:?}",
        shard.pending_timer_clone(),
        journal.snapshot()
    );

    proptest::prop_assert_eq!(shard.pending_timer_get(run), None);
    proptest::prop_assert_eq!(shard.run_state_contains(run), true);
    proptest::prop_assert_eq!(
        shard.runtime_state_get(run),
        Some(super::RuntimeState::Resumable)
    );
    match journal.snapshot() {
        Ok(events) => {
            proptest::prop_assert_eq!(
                events
                    .iter()
                    .any(|event| matches!(event, RuntimeJournalEvent::AskScheduled { .. })),
                false
            );
        }
        Err(error) => {
            return Err(proptest::test_runner::TestCaseError::fail(format!(
                "journal snapshot failed: {error:?}"
            )));
        }
    }
    Ok(())
}

#[test]
fn runtime_timer_fired_rejects_wrong_generation_authority() -> proptest::test_runner::TestCaseResult
{
    let config = small_config();
    let mut shard = Shard::new(config)?;
    let Some(workflow) = timed_wait_then_finish_workflow() else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "timed_wait_then_finish_workflow fixture must compile for generation mismatch test",
        ));
    };
    let run = super::RunId::new(7_111);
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
    let pending_before = shard.pending_timer_clone();
    let Some(active_timer) = pending_before.get(&run).copied() else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "timed wait must register one pending timer before generation mismatch test",
        ));
    };

    proptest::prop_assert_eq!(
        shard.enqueue(ShardCommand::TimerFired {
            run,
            generation: u64::MAX,
            deadline: active_timer.deadline,
            kind: active_timer.kind,
        }),
        Ok(())
    );

    proptest::prop_assert_eq!(shard.tick(), Err(RuntimeError::InvalidTimerFire));
    proptest::prop_assert_eq!(shard.pending_timer_clone(), pending_before);
    proptest::prop_assert_eq!(shard.counters().snapshot().runs_completed, 0);
    Ok(())
}

#[test]
fn runtime_timer_fired_rejects_wrong_deadline_authority() -> proptest::test_runner::TestCaseResult {
    let config = small_config();
    let mut shard = Shard::new(config)?;
    let Some(workflow) = timed_wait_then_finish_workflow() else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "timed_wait_then_finish_workflow fixture must compile for deadline mismatch test",
        ));
    };
    let run = super::RunId::new(7_112);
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
    let pending_before = shard.pending_timer_clone();
    let Some(active_timer) = pending_before.get(&run).copied() else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "timed wait must register one pending timer before deadline mismatch test",
        ));
    };
    let wrong_deadline = std::time::Instant::now() + std::time::Duration::from_secs(86_400);

    proptest::prop_assert_eq!(
        shard.enqueue(ShardCommand::TimerFired {
            run,
            generation: active_timer.generation,
            deadline: wrong_deadline,
            kind: active_timer.kind,
        }),
        Ok(())
    );

    proptest::prop_assert_eq!(shard.tick(), Err(RuntimeError::InvalidTimerFire));
    proptest::prop_assert_eq!(shard.pending_timer_clone(), pending_before);
    proptest::prop_assert_eq!(shard.counters().snapshot().runs_completed, 0);
    Ok(())
}

#[test]
fn runtime_timer_fired_rejects_wrong_kind_authority() -> proptest::test_runner::TestCaseResult {
    let config = small_config();
    let mut shard = Shard::new(config)?;
    let Some(workflow) = timed_wait_then_finish_workflow() else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "timed_wait_then_finish_workflow fixture must compile for kind mismatch test",
        ));
    };
    let run = super::RunId::new(7_113);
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
    let pending_before = shard.pending_timer_clone();
    let Some(active_timer) = pending_before.get(&run).copied() else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "timed wait must register one pending timer before kind mismatch test",
        ));
    };

    proptest::prop_assert_eq!(
        shard.enqueue(ShardCommand::TimerFired {
            run,
            generation: active_timer.generation,
            deadline: active_timer.deadline,
            kind: PendingTimerKind::Ask,
        }),
        Ok(())
    );

    proptest::prop_assert_eq!(shard.tick(), Err(RuntimeError::InvalidTimerFire));
    proptest::prop_assert_eq!(shard.pending_timer_clone(), pending_before);
    proptest::prop_assert_eq!(shard.counters().snapshot().runs_completed, 0);
    Ok(())
}
