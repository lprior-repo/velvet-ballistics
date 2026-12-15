#[test]
fn shard_action_failure_non_retryable_with_handler_routes_to_handler()
-> proptest::test_runner::TestCaseResult {
    let config = small_config();
    let mut shard = Shard::new(config)?;
    let workflow = workflow_fixture(
        action_with_error_handler_workflow(),
        "action_with_error_handler",
    )
    .map_err(proptest::test_runner::TestCaseError::fail)?;
    let run = super::RunId::new(743);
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

    let ticket = pending_action_ticket(&shard, run, vb_core::ids::StepIdx::new(1), 1);
    let failure = vb_core::action::ActionFailure {
        code: ActionFailureCode::Timeout,
        retry_policy: vb_core::action::RetryPolicy::NonRetryable,
        taint: vb_core::value::Taint::Clean,
        detail: None,
        encoded_len: 0,
    };
    proptest::prop_assert_eq!(
        shard.enqueue(ShardCommand::ActionFailed { ticket, failure }),
        Ok(())
    );
    proptest::prop_assert_eq!(shard.tick(), Ok(true));
    proptest::prop_assert_eq!(shard.counters().snapshot().runs_completed, 1);
    proptest::prop_assert_eq!(shard.counters().snapshot().runs_failed, 0);
    Ok(())
}

#[test]
fn shard_action_failure_with_wrong_run_in_ticket_returns_run_not_found()
-> proptest::test_runner::TestCaseResult {
    let config = small_config();
    let mut shard = Shard::new(config)?;
    let workflow = workflow_fixture(suspended_workflow(), "suspended_workflow")
        .map_err(proptest::test_runner::TestCaseError::fail)?;
    proptest::prop_assert_eq!(
        shard.enqueue(ShardCommand::SubmitWithInputs {
            inputs: Box::from([(vb_core::SlotIdx::ZERO, vb_core::SlotValue::I64(0))]),
            run: super::RunId::new(1),
            workflow,
            caps: vb_core::capability::CapabilitySet::empty()
        }),
        Ok(())
    );
    proptest::prop_assert_eq!(shard.tick(), Ok(true));

    let ticket = action_ticket(super::RunId::new(999), vb_core::ids::StepIdx::ZERO);
    let failure = timeout_failure();
    proptest::prop_assert_eq!(
        shard.enqueue(ShardCommand::ActionFailed { ticket, failure }),
        Ok(())
    );
    proptest::prop_assert_eq!(shard.tick(), Err(RuntimeError::RunNotFound));
    Ok(())
}

#[test]
fn shard_ask_answer_completes_ask_workflow() -> proptest::test_runner::TestCaseResult {
    let config = small_config();
    let mut shard = Shard::new(config)?;
    let workflow = workflow_fixture(ask_then_finish_workflow(), "ask_then_finish_workflow")
        .map_err(proptest::test_runner::TestCaseError::fail)?;
    let run = super::RunId::new(750);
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
    let ticket = shard
        .lookup_pending_ask_ticket(run, vb_core::ids::StepIdx::new(2))
        .ok_or_else(|| {
            proptest::test_runner::TestCaseError::fail("suspended ask must issue a ticket")
        })?;

    let answer = AskAnswer {
        ticket,
        answer_slot: SlotIdx::new(2),
        value: vb_core::value::SlotValue::I64(99),
        taint: vb_core::value::Taint::Clean,
        encoded_len: 0,
    };
    proptest::prop_assert_eq!(shard.enqueue(ShardCommand::AskAnswered { answer }), Ok(()));
    proptest::prop_assert_eq!(shard.tick(), Ok(true));

    proptest::prop_assert_eq!(shard.counters().snapshot().runs_completed, 1);
    proptest::prop_assert_eq!(shard.counters().snapshot().runs_failed, 0);
    proptest::prop_assert_eq!(shard.pending_timer_count(), 0);
    Ok(())
}

#[test]
fn shard_ask_answer_produces_ask_answered_trace_event() -> proptest::test_runner::TestCaseResult {
    let config = small_config();
    let mut shard = Shard::new(config)?;
    let workflow = workflow_fixture(ask_then_finish_workflow(), "ask_then_finish_workflow")
        .map_err(proptest::test_runner::TestCaseError::fail)?;
    let run = super::RunId::new(751);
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
    let ticket = shard
        .lookup_pending_ask_ticket(run, vb_core::ids::StepIdx::new(2))
        .ok_or_else(|| {
            proptest::test_runner::TestCaseError::fail("suspended ask must issue a ticket")
        })?;

    let answer = AskAnswer {
        ticket,
        answer_slot: SlotIdx::new(2),
        value: vb_core::value::SlotValue::Bool(true),
        taint: vb_core::value::Taint::Clean,
        encoded_len: 0,
    };
    proptest::prop_assert_eq!(shard.enqueue(ShardCommand::AskAnswered { answer }), Ok(()));
    proptest::prop_assert_eq!(shard.tick(), Ok(true));

    let events = shard.trace_ring_mut().drain();
    let found_ask_answered = events.iter().any(|e| {
        *e == TraceEvent::AskAnswered {
            run,
            step: vb_core::ids::StepIdx::new(2),
            slot: SlotIdx::new(2),
        }
    });
    proptest::prop_assert_eq!(found_ask_answered, true);
    Ok(())
}

#[test]
fn shard_ask_answer_for_wrong_ask_step_returns_invalid_action_completion()
-> proptest::test_runner::TestCaseResult {
    let config = small_config();
    let journal = std::sync::Arc::new(crate::journal::VolatileRuntimeJournal::new());
    let shared: SharedRuntimeJournal = journal.clone();
    let mut shard = Shard::new_with_journal(config, shared)?;
    let workflow = workflow_fixture(ask_then_finish_workflow(), "ask_then_finish_workflow")
        .map_err(proptest::test_runner::TestCaseError::fail)?;
    let run = super::RunId::new(752);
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

    let valid_ticket = shard
        .lookup_pending_ask_ticket(run, vb_core::ids::StepIdx::new(2))
        .ok_or_else(|| {
            proptest::test_runner::TestCaseError::fail("suspended ask must issue a ticket")
        })?;

    let invalid_ticket = AskTicket {
        ask_step: vb_core::ids::StepIdx::new(99),
        ..valid_ticket
    };

    let journal_before_invalid = journal.snapshot().map_err(|e| {
        proptest::test_runner::TestCaseError::fail(format!(
            "journal snapshot before invalid answer failed: {e:?}"
        ))
    })?;

    let answer = AskAnswer {
        ticket: invalid_ticket,
        answer_slot: SlotIdx::new(2),
        value: vb_core::value::SlotValue::Bool(true),
        taint: vb_core::value::Taint::Clean,
        encoded_len: 0,
    };
    proptest::prop_assert_eq!(shard.enqueue(ShardCommand::AskAnswered { answer }), Ok(()));
    proptest::prop_assert_eq!(shard.tick(), Err(RuntimeError::InvalidActionCompletion));

    proptest::prop_assert_eq!(shard.pending_timer_count(), 1);
    proptest::prop_assert_eq!(shard.counters().snapshot().runs_completed, 0);

    let journal_after_invalid = journal.snapshot().map_err(|e| {
        proptest::test_runner::TestCaseError::fail(format!(
            "journal snapshot after invalid answer failed: {e:?}"
        ))
    })?;
    proptest::prop_assert_eq!(
        journal_after_invalid,
        journal_before_invalid,
        "rejected invalid answer must leave journal unchanged"
    );

    let valid_answer = AskAnswer {
        ticket: valid_ticket,
        answer_slot: SlotIdx::new(2),
        value: vb_core::value::SlotValue::I64(99),
        taint: vb_core::value::Taint::Clean,
        encoded_len: 0,
    };
    proptest::prop_assert_eq!(
        shard.enqueue(ShardCommand::AskAnswered {
            answer: valid_answer
        }),
        Ok(())
    );
    proptest::prop_assert_eq!(shard.tick(), Ok(true));

    proptest::prop_assert_eq!(shard.counters().snapshot().runs_completed, 1);
    proptest::prop_assert_eq!(shard.counters().snapshot().runs_failed, 0);
    proptest::prop_assert_eq!(shard.pending_timer_count(), 0);
    Ok(())
}

#[test]
fn shard_timer_fire_for_wait_produces_wait_resolved_journal()
-> proptest::test_runner::TestCaseResult {
    let config = small_config();
    let journal = std::sync::Arc::new(crate::journal::VolatileRuntimeJournal::new());
    let shared: SharedRuntimeJournal = journal.clone();
    let mut shard = Shard::new_with_journal(config, shared)?;
    let workflow = workflow_fixture(timed_wait_then_finish_workflow(), "timed_wait_then_finish")
        .map_err(proptest::test_runner::TestCaseError::fail)?;
    let run = super::RunId::new(760);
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

    proptest::prop_assert_eq!(
        timer_command(&shard, run).map(|command| shard.enqueue(command)),
        Some(Ok(()))
    );
    proptest::prop_assert_eq!(shard.tick(), Ok(true));
    proptest::prop_assert_eq!(shard.counters().snapshot().runs_completed, 1);

    proptest::prop_assert!(
        matches!(journal.snapshot(), Ok(events) if events.contains(&RuntimeJournalEvent::WaitResolved { run, step: vb_core::ids::StepIdx::new(1) })),
        "assertion failed: {}",
        stringify!(
            matches!(journal.snapshot(), Ok(events) if events.contains(&RuntimeJournalEvent::WaitResolved { run, step: vb_core::ids::StepIdx::new(1) }))
        )
    );
    Ok(())
}

#[test]
fn shard_timer_fire_for_ask_timeout_fails_run() -> proptest::test_runner::TestCaseResult {
    let config = small_config();
    let journal = std::sync::Arc::new(crate::journal::VolatileRuntimeJournal::new());
    let shared: SharedRuntimeJournal = journal.clone();
    let mut shard = Shard::new_with_journal(config, shared)?;
    let workflow = timed_ask_without_answer_workflow()
        .ok_or_else(|| "timed ask workflow fixture must build".to_owned())
        .map_err(proptest::test_runner::TestCaseError::fail)?;
    let run = super::RunId::new(761);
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

    proptest::prop_assert_eq!(
        timer_command(&shard, run).map(|command| shard.enqueue(command)),
        Some(Ok(()))
    );
    proptest::prop_assert_eq!(shard.tick(), Ok(true));
    proptest::prop_assert_eq!(shard.counters().snapshot().runs_failed, 1);
    proptest::prop_assert_eq!(shard.counters().snapshot().runs_completed, 0);
    proptest::prop_assert!(
        matches!(journal.snapshot(), Ok(events) if events.contains(&RuntimeJournalEvent::AskTimedOut { run, step: vb_core::ids::StepIdx::new(2) })),
        "assertion failed: {}",
        stringify!(
            matches!(journal.snapshot(), Ok(events) if events.contains(&RuntimeJournalEvent::AskTimedOut { run, step: vb_core::ids::StepIdx::new(2) }))
        )
    );
    Ok(())
}

#[derive(Debug)]
struct CancelAppendFailsJournal;

impl crate::journal::RuntimeJournal for CancelAppendFailsJournal {
    fn durability_profile(&self) -> Option<vb_storage::DurabilityProfile> {
        Some(vb_storage::DurabilityProfile::Volatile)
    }

    fn append(&self, event: RuntimeJournalEvent) -> crate::RuntimeResult<()> {
        self.append_sequenced(event, vb_storage::EventSeq::ZERO)
    }

    fn append_sequenced(
        &self,
        event: RuntimeJournalEvent,
        _seq: vb_storage::EventSeq,
    ) -> crate::RuntimeResult<()> {
        if matches!(event, RuntimeJournalEvent::RunCancelled { .. }) {
            return Err(RuntimeError::JournalPoisoned);
        }
        Ok(())
    }

    fn append_sequenced_batch(
        &self,
        events: &[RuntimeJournalEvent],
        _start_seq: vb_storage::EventSeq,
    ) -> crate::RuntimeResult<()> {
        if events
            .iter()
            .any(|event| matches!(event, RuntimeJournalEvent::RunCancelled { .. }))
        {
            return Err(RuntimeError::JournalPoisoned);
        }
        Ok(())
    }

    fn probe(&self) -> crate::RuntimeResult<()> {
        Ok(())
    }
}

#[derive(Debug)]
struct TerminalAppendFailsJournal;

impl crate::journal::RuntimeJournal for TerminalAppendFailsJournal {
    fn append(&self, event: RuntimeJournalEvent) -> crate::RuntimeResult<()> {
        self.append_sequenced(event, vb_storage::EventSeq::ZERO)
    }

    fn append_sequenced(
        &self,
        event: RuntimeJournalEvent,
        _seq: vb_storage::EventSeq,
    ) -> crate::RuntimeResult<()> {
        if matches!(
            event,
            RuntimeJournalEvent::RunFailed { .. } | RuntimeJournalEvent::RunFinished { .. }
        ) {
            return Err(RuntimeError::JournalPoisoned);
        }
        Ok(())
    }

    fn probe(&self) -> crate::RuntimeResult<()> {
        Ok(())
    }
}

#[test]
fn shard_cancel_append_failure_preserves_run_state_and_pending_timer()
-> proptest::test_runner::TestCaseResult {
    let shared: SharedRuntimeJournal = std::sync::Arc::new(CancelAppendFailsJournal);
    let mut shard = Shard::new_with_journal(small_config(), shared)?;
    let workflow = timed_ask_without_answer_workflow()
        .ok_or_else(|| "timed ask workflow fixture must build".to_owned())
        .map_err(proptest::test_runner::TestCaseError::fail)?;
    let run = super::RunId::new(762);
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
    proptest::prop_assert_eq!(shard.pending_timer_contains(run), true);
    proptest::prop_assert_eq!(shard.run_state_contains(run), true);

    proptest::prop_assert_eq!(
        shard.enqueue(ShardCommand::Cancel { run, reason: None }),
        Ok(())
    );
    proptest::prop_assert_eq!(shard.tick(), Err(RuntimeError::JournalPoisoned));

    proptest::prop_assert_eq!(shard.pending_timer_contains(run), true);
    proptest::prop_assert_eq!(shard.run_state_contains(run), true);
    proptest::prop_assert_eq!(shard.terminal_runs_contains(run), false);
    proptest::prop_assert_eq!(shard.counters().snapshot().runs_failed, 0);
    Ok(())
}

#[test]
fn terminal_append_failure_reports_rollback_failure_without_laundering()
-> proptest::test_runner::TestCaseResult {
    let shared: SharedRuntimeJournal = std::sync::Arc::new(TerminalAppendFailsJournal);
    let mut config = small_config();
    config.max_active_runs = 1;
    let mut shard = Shard::new_with_journal(config, shared)?;
    let run = super::RunId::new(763);
    let workflow = suspended_workflow()
        .ok_or_else(|| "suspended workflow fixture must build".to_owned())
        .map_err(proptest::test_runner::TestCaseError::fail)?;
    let frame = vb_core::frame::RunFrame::new(run, vb_core::ids::StepIdx::ZERO, 1, 1)?;
    let state = RunState {
        run_attempt: core::num::NonZeroU16::MIN,
        registered_execution: crate::shard::types::RegisteredExecutionMode::Live,
        frame,
        workflow,
        store: vb_core::value_store::ValueStore::new(),
        action_attempts: super::new_action_attempts(1),
        admission: None,
        run_started_millis: None,
        collect_states: crate::primitives::collect::CollectStates::new(),
        journal_bytes_written: 0,
        action_contracts: Box::new([]),
    };

    shard.admit_run_state(run, state, super::RuntimeState::Running)?;
    shard.checked_out_run_insert(run)?;
    let state = shard
        .run_state_remove(run)
        .ok_or_else(|| "admitted run must check out for terminal rollback test".to_owned())
        .map_err(proptest::test_runner::TestCaseError::fail)?;
    shard.seed_journal_sequence(run, vb_storage::EventSeq::ZERO)?;
    shard.max_active_runs = 0;

    let result = shard.fail_run_state(run, state);

    proptest::prop_assert!(
        matches!(
            result,
            Err(RuntimeError::RollbackFailed {
                operation,
                ref primary,
                ref rollback,
            }) if operation == "fail_run_state"
                && matches!(primary.as_ref(), RuntimeError::JournalPoisoned)
                && matches!(
                    rollback.as_ref(),
                    RuntimeError::ActiveRunCapacityExceeded { capacity: 0 }
                )
        ),
        "expected rollback failure to preserve original and rollback errors, got {result:?}"
    );
    Ok(())
}

#[test]
fn shard_cancel_removes_pending_ask_timer() -> proptest::test_runner::TestCaseResult {
    let config = small_config();
    let mut shard = Shard::new(config)?;
    let workflow = workflow_fixture(
        timed_ask_without_answer_workflow(),
        "timed_ask_without_answer",
    )
    .map_err(proptest::test_runner::TestCaseError::fail)?;
    let run = super::RunId::new(770);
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

    proptest::prop_assert_eq!(
        shard.enqueue(ShardCommand::Cancel { run, reason: None }),
        Ok(())
    );
    proptest::prop_assert_eq!(shard.tick(), Ok(true));
    proptest::prop_assert_eq!(shard.pending_timer_count(), 0);
    proptest::prop_assert_eq!(shard.counters().snapshot().runs_failed, 1);
    Ok(())
}
