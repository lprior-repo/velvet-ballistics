#[test]
fn future_attempt_completion_rejected_when_current_attempt_exists()
-> proptest::test_runner::TestCaseResult {
    let mut shard = Shard::new(small_config())?;
    let Some(wf) = suspended_workflow() else {
        proptest::prop_assert_eq!(None::<()>, Some(()), "missing suspended workflow fixture");
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let run = RunId::new(40_001);
    proptest::prop_assert_eq!(
        shard.enqueue(ShardCommand::SubmitWithInputsAndContracts {
            run,
            workflow: wf,
            caps: crate::shard::tests::test_fixtures::contract_capability_for(ActionId::new(0)),
            action_contracts: crate::shard::tests::test_fixtures::contracts_through(ActionId::new(
                0
            )),
            inputs: Box::from([(SlotIdx::ZERO, SlotValue::I64(0))])
        }),
        Ok(())
    );
    proptest::prop_assert_eq!(shard.tick(), Ok(true));
    let Some(state) = shard.run_state_get_mut(run) else {
        proptest::prop_assert_eq!(None::<()>, Some(()), "run should remain active");
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    proptest::prop_assert_eq!(state.action_attempts.get(0).copied(), Some(1));
    let output = ActionOutputReady {
        output_slot: SlotIdx::ZERO,
        value: SlotValue::I64(7),
        taint: Taint::Clean,
        encoded_len: 2,
    };
    proptest::prop_assert_eq!(
        shard.enqueue(ShardCommand::ActionCompleted {
            ticket: ActionTicket {
                capacity: 3,
                ..make_ticket(run, StepIdx::ZERO, 2)
            },
            output,
        }),
        Ok(())
    );
    proptest::prop_assert_eq!(shard.tick(), Err(RuntimeError::InvalidActionCompletion));
    Ok(())
}

#[test]
fn future_attempt_completion_mismatch_is_action_failed_code()
-> proptest::test_runner::TestCaseResult {
    let mut shard = Shard::new(small_config())?;
    let Some(wf) = suspended_workflow() else {
        proptest::prop_assert_eq!(None::<()>, Some(()), "missing suspended workflow fixture");
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let run = RunId::new(40_002);
    proptest::prop_assert_eq!(
        shard.enqueue(ShardCommand::SubmitWithInputsAndContracts {
            run,
            workflow: wf,
            caps: crate::shard::tests::test_fixtures::contract_capability_for(ActionId::new(0)),
            action_contracts: crate::shard::tests::test_fixtures::contracts_through(ActionId::new(
                0
            )),
            inputs: Box::from([(SlotIdx::ZERO, SlotValue::I64(0))])
        }),
        Ok(())
    );
    proptest::prop_assert_eq!(shard.tick(), Ok(true));
    let output = ActionOutputReady {
        output_slot: SlotIdx::ZERO,
        value: SlotValue::I64(7),
        taint: Taint::Clean,
        encoded_len: 2,
    };
    let error = RuntimeError::InvalidActionCompletion;
    proptest::prop_assert_eq!(error.runtime_code(), Some("ACTION_FAILED"));
    proptest::prop_assert_eq!(
        shard.enqueue(ShardCommand::ActionCompleted {
            ticket: ActionTicket {
                capacity: 3,
                ..make_ticket(run, StepIdx::ZERO, 4)
            },
            output,
        }),
        Ok(())
    );
    proptest::prop_assert_eq!(shard.tick(), Err(error));
    Ok(())
}

#[test]
fn stale_attempt_completion_leaves_run_counters_journal_and_frame_unchanged()
-> proptest::test_runner::TestCaseResult {
    let journal = std::sync::Arc::new(crate::journal::VolatileRuntimeJournal::new());
    let shared: SharedRuntimeJournal = journal.clone();
    let mut shard = Shard::new_with_journal(small_config(), shared)?;
    let Some(wf) = suspended_workflow() else {
        proptest::prop_assert_eq!(None::<()>, Some(()), "missing suspended workflow fixture");
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let run = RunId::new(41);
    proptest::prop_assert_eq!(
        shard.enqueue(ShardCommand::SubmitWithInputsAndContracts {
            run,
            workflow: wf,
            caps: crate::shard::tests::test_fixtures::contract_capability_for(ActionId::new(0)),
            action_contracts: crate::shard::tests::test_fixtures::contracts_through(ActionId::new(
                0
            )),
            inputs: Box::from([(SlotIdx::ZERO, SlotValue::I64(0))])
        }),
        Ok(())
    );
    proptest::prop_assert_eq!(shard.tick(), Ok(true));
    let Some(state) = shard.run_state_get_mut(run) else {
        proptest::prop_assert_eq!(None::<()>, Some(()), "run should remain active");
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    if let Some(attempt) = state.action_attempts.get_mut(0) {
        *attempt = 3;
    }
    let frame_before = state.frame.clone();
    let step_state_before = state.frame.step_state(StepIdx::ZERO);
    let attempts_before = state.action_attempts.clone();
    let counters_before = shard.counters().snapshot();
    let journal_before = journal.snapshot();
    let trace_before = shard
        .trace_ring()
        .snapshot_for_run(run, shard.trace_ring().capacity());
    let output = ActionOutputReady {
        output_slot: SlotIdx::ZERO,
        value: SlotValue::I64(7),
        taint: Taint::Clean,
        encoded_len: 2,
    };
    proptest::prop_assert_eq!(
        shard.enqueue(ShardCommand::ActionCompleted {
            ticket: ActionTicket {
                capacity: 3,
                ..make_ticket(run, StepIdx::ZERO, 2)
            },
            output,
        }),
        Ok(())
    );
    proptest::prop_assert_eq!(shard.tick(), Err(RuntimeError::InvalidActionCompletion));
    let Some(state_after) = shard.run_state_get_mut(run) else {
        proptest::prop_assert_eq!(
            None::<()>,
            Some(()),
            "run should remain active after rejection"
        );
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    proptest::prop_assert_eq!(state_after.frame.pc(), frame_before.pc());
    proptest::prop_assert_eq!(
        state_after.frame.step_state(StepIdx::ZERO),
        step_state_before
    );
    proptest::prop_assert_eq!(&state_after.frame, &frame_before);
    proptest::prop_assert_eq!(&state_after.action_attempts, &attempts_before);
    proptest::prop_assert_eq!(shard.counters().snapshot(), counters_before);
    proptest::prop_assert_eq!(journal.snapshot(), journal_before);
    proptest::prop_assert_eq!(
        shard
            .trace_ring()
            .snapshot_for_run(run, shard.trace_ring().capacity()),
        trace_before
    );
    Ok(())
}

#[test]
fn scheduling_propagates_zero_retry_policy_error() -> proptest::test_runner::TestCaseResult {
    let mut shard = Shard::new(small_config())?;
    let Some(wf) = zero_retry_policy_workflow() else {
        proptest::prop_assert_eq!(
            None::<()>,
            Some(()),
            "missing zero retry policy workflow fixture"
        );
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    proptest::prop_assert_eq!(
        shard.enqueue(ShardCommand::SubmitWithInputsAndContracts {
            run: RunId::new(42),
            workflow: wf,
            caps: crate::shard::tests::test_fixtures::contract_capability_for(
                vb_core::ActionId::new(0)
            ),
            inputs: Box::from([(SlotIdx::ZERO, SlotValue::I64(0))]),
            action_contracts: crate::shard::tests::test_fixtures::contracts_through(
                vb_core::ActionId::new(0)
            )
        }),
        Ok(())
    );
    proptest::prop_assert_eq!(
        shard.tick(),
        Err(RuntimeError::UnsupportedOperation {
            operation: "retry_policy_attempts_zero",
        })
    );
    Ok(())
}

#[test]
fn legacy_action_completed_on_suspended_run_succeeds() -> proptest::test_runner::TestCaseResult {
    let mut shard = Shard::new(small_config())?;
    let Some(wf) = suspended_workflow() else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let run = RunId::new(50);
    proptest::prop_assert_eq!(
        shard.enqueue(ShardCommand::SubmitWithInputsAndContracts {
            run,
            workflow: wf,
            caps: crate::shard::tests::test_fixtures::contract_capability_for(ActionId::new(0)),
            action_contracts: crate::shard::tests::test_fixtures::contracts_through(ActionId::new(
                0
            )),
            inputs: Box::from([(SlotIdx::ZERO, SlotValue::I64(0))])
        }),
        Ok(())
    );
    proptest::prop_assert_eq!(shard.tick(), Ok(true));
    proptest::prop_assert_eq!(
        shard.enqueue(ShardCommand::ActionCompletedLegacy {
            run,
            step: StepIdx::ZERO,
        }),
        Ok(())
    );
    proptest::prop_assert_eq!(shard.tick(), Ok(true));
    let found = shard.trace_ring_mut().drain().iter().any(|e| {
        *e == TraceEvent::ActionCompleted {
            run,
            step: StepIdx::ZERO,
        }
    });
    proptest::prop_assert_eq!(found, true);
    Ok(())
}

#[test]
fn legacy_action_completed_unknown_run_returns_run_not_found()
-> proptest::test_runner::TestCaseResult {
    let mut shard = Shard::new(small_config())?;
    proptest::prop_assert_eq!(
        shard.enqueue(ShardCommand::ActionCompletedLegacy {
            run: RunId::new(9999),
            step: StepIdx::ZERO,
        }),
        Ok(())
    );
    proptest::prop_assert_eq!(shard.tick(), Err(RuntimeError::RunNotFound));
    Ok(())
}

#[test]
fn legacy_action_completion_journal_first() -> proptest::test_runner::TestCaseResult {
    struct LegacyStepFailsJournal;
    impl crate::journal::RuntimeJournal for LegacyStepFailsJournal {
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
            if matches!(event, RuntimeJournalEvent::StepSucceeded { .. }) {
                return Err(RuntimeError::StorageJournalAppend {
                    source: std::sync::Arc::new(vb_storage::JournalError::WriteLockPoisoned),
                });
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
                .any(|event| matches!(event, RuntimeJournalEvent::StepSucceeded { .. }))
            {
                return Err(RuntimeError::StorageJournalAppend {
                    source: std::sync::Arc::new(vb_storage::JournalError::WriteLockPoisoned),
                });
            }
            Ok(())
        }
        fn probe(&self) -> crate::RuntimeResult<()> {
            Ok(())
        }
    }

    let shared: SharedRuntimeJournal = std::sync::Arc::new(LegacyStepFailsJournal);
    let mut shard = Shard::new_with_journal(small_config(), shared)?;
    let wf = require_workflow("suspended_workflow", suspended_workflow())
        .map_err(proptest::test_runner::TestCaseError::fail)?;
    let run = RunId::new(50_010);
    proptest::prop_assert_eq!(
        shard.enqueue(ShardCommand::SubmitWithInputsAndContracts {
            run,
            workflow: wf,
            caps: crate::shard::tests::test_fixtures::contract_capability_for(ActionId::new(0)),
            action_contracts: crate::shard::tests::test_fixtures::contracts_through(ActionId::new(
                0
            )),
            inputs: Box::from([(SlotIdx::ZERO, SlotValue::I64(0))])
        }),
        Ok(())
    );
    proptest::prop_assert_eq!(shard.tick(), Ok(true));
    let frame_before = shard
        .run_state_get(run)
        .ok_or_else(|| {
            proptest::test_runner::TestCaseError::fail("run should remain active after submit")
        })?
        .frame
        .clone();
    let pc_before = frame_before.pc();
    let step_state_before = frame_before.step_state(StepIdx::ZERO);
    let executed_before = frame_before.executed();
    let counters_before = shard.counters().snapshot();
    let seq_before = shard.journal_sequences.get(&run).copied();

    proptest::prop_assert_eq!(
        shard.enqueue(ShardCommand::ActionCompletedLegacy {
            run,
            step: StepIdx::ZERO,
        }),
        Ok(())
    );
    let result = shard.tick();
    proptest::prop_assert!(
        matches!(
            &result,
            Err(RuntimeError::StorageJournalAppend { source })
                if matches!(source.as_ref(), vb_storage::JournalError::WriteLockPoisoned)
        ),
        "expected typed StorageJournalAppend(WriteLockPoisoned), got {result:?}"
    );

    let frame_after = shard
        .run_state_get(run)
        .ok_or_else(|| {
            proptest::test_runner::TestCaseError::fail(
                "run must remain active after rejected legacy completion",
            )
        })?
        .frame
        .clone();
    proptest::prop_assert_eq!(frame_after.pc(), pc_before, "pc must be unchanged");
    proptest::prop_assert_eq!(
        frame_after.step_state(StepIdx::ZERO),
        step_state_before,
        "step state must be unchanged"
    );
    proptest::prop_assert_eq!(
        frame_after.executed(),
        executed_before,
        "executed count must be unchanged"
    );
    proptest::prop_assert_eq!(frame_after, frame_before, "frame must be byte-equal");
    proptest::prop_assert_eq!(shard.counters().snapshot(), counters_before);
    proptest::prop_assert_eq!(shard.journal_sequences.get(&run).copied(), seq_before);
    Ok(())
}

#[test]
fn handle_ask_answer_batch_append_failures_leave_no_partial_rows()
-> proptest::test_runner::TestCaseResult {
    struct AskAnswerBatchFailsOnce {
        run: RunId,
        fail_index: usize,
        failed: std::sync::atomic::AtomicBool,
        events: std::sync::Mutex<Vec<RuntimeJournalEvent>>,
    }

    impl AskAnswerBatchFailsOnce {
        fn snapshot(&self) -> Result<Vec<RuntimeJournalEvent>, String> {
            self.events
                .lock()
                .map_err(|_| String::from("test journal mutex poisoned"))
                .map(|events| events.clone())
        }

        fn is_target_answer_event(&self, index: usize, event: &RuntimeJournalEvent) -> bool {
            match index {
                0 => self.is_target_slot_written(event),
                1 => self.is_target_ask_answered(event),
                2 => self.is_target_step_succeeded(event),
                _ => false,
            }
        }

        fn is_target_slot_written(&self, event: &RuntimeJournalEvent) -> bool {
            matches!(
                event,
                RuntimeJournalEvent::SlotWritten { run, slot, .. }
                    if *run == self.run && *slot == SlotIdx::new(2)
            )
        }

        fn is_target_ask_answered(&self, event: &RuntimeJournalEvent) -> bool {
            matches!(
                event,
                RuntimeJournalEvent::AskAnswered { run, step, slot }
                    if *run == self.run && *step == StepIdx::new(2) && *slot == SlotIdx::new(2)
            )
        }

        fn is_target_step_succeeded(&self, event: &RuntimeJournalEvent) -> bool {
            matches!(
                event,
                RuntimeJournalEvent::StepSucceeded {
                    run, step, output, ..
                } if *run == self.run && *step == StepIdx::new(2) && *output == SlotIdx::new(2)
            )
        }
    }

    impl crate::journal::RuntimeJournal for AskAnswerBatchFailsOnce {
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
            for (index, event) in events.iter().enumerate() {
                if self.fail_index == index
                    && self.is_target_answer_event(index, event)
                    && !self.failed.swap(true, std::sync::atomic::Ordering::SeqCst)
                {
                    return Err(RuntimeError::StorageJournalAppend {
                        source: std::sync::Arc::new(vb_storage::JournalError::WriteLockPoisoned),
                    });
                }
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

    for (fail_index, run) in [RunId::new(50_041), RunId::new(50_042), RunId::new(50_043)]
        .into_iter()
        .enumerate()
    {
        let journal = std::sync::Arc::new(AskAnswerBatchFailsOnce {
            run,
            fail_index,
            failed: std::sync::atomic::AtomicBool::new(false),
            events: std::sync::Mutex::new(Vec::new()),
        });
        let shared: SharedRuntimeJournal = journal.clone();
        let mut shard = Shard::new_with_journal(small_config(), shared)?;
        submit_run(
            &mut shard,
            run,
            require_workflow("ask", ask_workflow())
                .map_err(proptest::test_runner::TestCaseError::fail)?,
            &[],
        );
        let ticket = shard
            .lookup_pending_ask_ticket(run, StepIdx::new(2))
            .ok_or_else(|| {
                proptest::test_runner::TestCaseError::fail("suspended ask must issue a ticket")
            })?;
        let answer = AskAnswer {
            ticket,
            answer_slot: SlotIdx::new(2),
            value: SlotValue::I64(77),
            taint: Taint::Clean,
            encoded_len: 0,
        };
        let frame_before = shard
            .run_state_get(run)
            .ok_or_else(|| {
                proptest::test_runner::TestCaseError::fail(
                    "run should remain active after ask suspension",
                )
            })?
            .frame
            .clone();
        let timers_before = shard.pending_timer_clone();
        let counters_before = shard.counters().snapshot();
        let seq_before = shard.journal_sequences.get(&run).copied();
        let journal_before = journal
            .snapshot()
            .map_err(proptest::test_runner::TestCaseError::fail)?;
        let trace_before = shard
            .trace_ring()
            .snapshot_for_run(run, shard.trace_ring().capacity());

        proptest::prop_assert_eq!(shard.enqueue(ShardCommand::AskAnswered { answer }), Ok(()));
        let result = shard.tick();
        proptest::prop_assert!(
            matches!(
                &result,
                Err(RuntimeError::StorageJournalAppend { source })
                    if matches!(source.as_ref(), vb_storage::JournalError::WriteLockPoisoned)
            ),
            "expected typed StorageJournalAppend(WriteLockPoisoned), got {result:?}"
        );
        let frame_after = shard
            .run_state_get(run)
            .ok_or_else(|| {
                proptest::test_runner::TestCaseError::fail(
                    "run must remain active after rejected ask answer",
                )
            })?
            .frame
            .clone();
        proptest::prop_assert_eq!(frame_after, frame_before, "frame must be unchanged");
        proptest::prop_assert_eq!(shard.pending_timer_clone(), timers_before);
        proptest::prop_assert_eq!(shard.counters().snapshot(), counters_before);
        proptest::prop_assert_eq!(shard.journal_sequences.get(&run).copied(), seq_before);
        proptest::prop_assert_eq!(
            journal
                .snapshot()
                .map_err(proptest::test_runner::TestCaseError::fail)?,
            journal_before,
            "{}",
            format_args!("failed batch index {fail_index} must not append partial answer rows")
        );
        proptest::prop_assert_eq!(
            shard
                .trace_ring()
                .snapshot_for_run(run, shard.trace_ring().capacity()),
            trace_before,
            "trace ring must be unchanged"
        );

        proptest::prop_assert_eq!(shard.enqueue(ShardCommand::AskAnswered { answer }), Ok(()));
        proptest::prop_assert_eq!(shard.tick(), Ok(true));
        proptest::prop_assert_eq!(shard.pending_timer_count(), 0);
        proptest::prop_assert_eq!(shard.counters().snapshot().runs_completed, 1);
        let journal_after_retry = journal
            .snapshot()
            .map_err(proptest::test_runner::TestCaseError::fail)?;
        proptest::prop_assert_eq!(
            journal_after_retry
                .iter()
                .filter(|event| {
                    matches!(
                        event,
                        RuntimeJournalEvent::SlotWritten { run: event_run, slot, .. }
                            if *event_run == run && *slot == SlotIdx::new(2)
                    )
                })
                .count(),
            1,
            "retry must append exactly one SlotWritten answer row"
        );
        proptest::prop_assert_eq!(
            journal_after_retry
                .iter()
                .filter(|event| {
                    matches!(
                        event,
                        RuntimeJournalEvent::AskAnswered { run: event_run, step, slot }
                            if *event_run == run
                                && *step == StepIdx::new(2)
                                && *slot == SlotIdx::new(2)
                    )
                })
                .count(),
            1,
            "retry must append exactly one AskAnswered row"
        );
        proptest::prop_assert_eq!(
            journal_after_retry
                .iter()
                .filter(|event| {
                    matches!(
                        event,
                        RuntimeJournalEvent::StepSucceeded { run: event_run, step, output, .. }
                            if *event_run == run
                                && *step == StepIdx::new(2)
                                && *output == SlotIdx::new(2)
                    )
                })
                .count(),
            1,
            "retry must append exactly one StepSucceeded answer row"
        );
    }
    Ok(())
}
