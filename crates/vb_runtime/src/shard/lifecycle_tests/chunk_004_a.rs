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
fn scheduling_with_a_zero_retry_policy_fails_the_run_and_not_the_tick()
-> proptest::test_runner::TestCaseResult {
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
    proptest::prop_assert_eq!(shard.tick(), Ok(true));
    proptest::prop_assert!(shard.terminal_runs_contains(RunId::new(42)));
    proptest::prop_assert!(!shard.run_state_contains(RunId::new(42)));
    proptest::prop_assert_eq!(shard.counters().snapshot().runs_failed, 1);
    Ok(())
}

#[test]
fn legacy_action_completed_on_suspended_run_cannot_consume_ticket()
-> proptest::test_runner::TestCaseResult {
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
    let pending = shard
        .pending_action_get(run)
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("missing dispatch"))?;
    let seq = shard.journal_sequence_for(run);
    shard.enqueue(ShardCommand::ActionCompletedLegacy {
        run,
        step: pending.step,
    })?;
    proptest::prop_assert_eq!(shard.tick(), Err(RuntimeError::InvalidActionCompletion));
    proptest::prop_assert_eq!(shard.pending_action_get(run), Some(pending));
    proptest::prop_assert_eq!(shard.journal_sequence_for(run), seq);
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
fn handle_ask_answer_batch_append_failures_leave_no_partial_rows()
-> proptest::test_runner::TestCaseResult {
    struct AskAnswerBatchFailsOnce {
        run: RunId,
        fail_index: usize,
        batches: std::sync::Mutex<Vec<(EventSeq, usize)>>,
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
            start_seq: vb_storage::EventSeq,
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
            self.batches
                .lock()
                .map_err(|_| RuntimeError::JournalPoisoned)?
                .push((start_seq, events.len()));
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

    use RuntimeJournalEvent as E;
    use proptest::test_runner::TestCaseError;
    use vb_storage::EventSeq;
    let mut rows = std::collections::BTreeSet::new();
    for row in include_str!("../../../tests/fixtures/ask_commit.txt").lines() {
        proptest::prop_assert!(rows.insert(row), "duplicate ask commit: {}", row);
    }
    let faults = [
        "Batch0",
        "Batch1",
        "Batch2",
        "OutsideAnswer",
        "OutsideResume",
        "Oversize",
        "Secret",
        "SecretOversize",
        "Stale",
        "StaleOversize",
        "StaleSecret",
        "WrongAnswer",
        "WrongResume",
        "WrongRun",
        "WrongStep",
        "WrongTicketSlot",
    ];
    let run = RunId::new(50_041);
    let slot = SlotIdx::new(2);
    let step = StepIdx::new(2);
    let max = ResourceContract::DEFAULT.max_ipc_payload_bytes;
    for channel in ["Direct", "Ipc"] {
        for fault in faults {
            let fail_index = match fault {
                "Batch0" => 0,
                "Batch1" => 1,
                "Batch2" => 2,
                _ => usize::MAX,
            };
            let journal = std::sync::Arc::new(AskAnswerBatchFailsOnce {
                run,
                fail_index,
                failed: std::sync::atomic::AtomicBool::new(false),
                events: std::sync::Mutex::new(Vec::new()),
                batches: std::sync::Mutex::new(Vec::new()),
            });
            let shared: SharedRuntimeJournal = journal.clone();
            let mut shard = Shard::new_with_journal(small_config(), shared)?;
            submit_run(
                &mut shard,
                run,
                require_workflow("ask", ask_workflow()).map_err(TestCaseError::fail)?,
                &[],
            );
            let ticket = shard
                .lookup_pending_ask_ticket(run, step)
                .ok_or_else(|| TestCaseError::fail("missing ask"))?;
            let seq = shard.journal_sequence_for(run);
            let valid =
                AskAnswer::with_encoded_len(ticket, slot, SlotValue::I64(77), Taint::Clean, max);
            let mut rejected = valid;
            match fault {
                "Batch0" | "Batch1" | "Batch2" => {}
                "WrongRun" => rejected.ticket.run = RunId::new(70_701),
                "WrongStep" => rejected.ticket.ask_step = StepIdx::ZERO,
                "WrongResume" => rejected.ticket.resume_step = StepIdx::new(4),
                "OutsideResume" => rejected.ticket.resume_step = StepIdx::new(5),
                "WrongAnswer" => rejected.answer_slot = SlotIdx::ZERO,
                "OutsideAnswer" => rejected.answer_slot = SlotIdx::new(3),
                "WrongTicketSlot" => rejected.ticket.answer_slot = SlotIdx::ZERO,
                "Stale" | "StaleSecret" | "StaleOversize" => {
                    rejected.ticket.boundary_seq = EventSeq::ZERO
                }
                "Secret" | "Oversize" | "SecretOversize" => {}
                _ => return Err(TestCaseError::fail(fault)),
            }
            if fault.contains("Secret") {
                rejected.taint = Taint::Secret;
            }
            if fault.contains("Oversize") {
                rejected.encoded_len = max + 1;
            }
            for (phase, answer) in [rejected, valid, valid].into_iter().enumerate() {
                let frame = shard.run_state_get(run).map(|s| s.frame.clone());
                let timers = shard.pending_timer_clone();
                let counters = shard.counters().snapshot();
                let before = journal.snapshot().map_err(TestCaseError::fail)?;
                let trace = shard
                    .trace_ring()
                    .snapshot_for_run(run, shard.trace_ring().capacity());
                let previous_seq = shard.journal_sequences.get(&run).copied();
                let command = if channel == "Ipc" {
                    ShardCommand::IpcAskAnswered { answer }
                } else {
                    ShardCommand::AskAnswered { answer }
                };
                proptest::prop_assert_eq!(shard.enqueue(command), Ok(()));
                let result = match shard.tick() {
                    Ok(true) => "Ok",
                    Err(RuntimeError::StorageJournalAppend { source })
                        if matches!(
                            source.as_ref(),
                            vb_storage::JournalError::WriteLockPoisoned
                        ) =>
                    {
                        "AppendFailed"
                    }
                    Err(RuntimeError::RunNotFound) => "NotFound",
                    Err(RuntimeError::InvalidActionCompletion) => "Invalid",
                    Err(RuntimeError::SecretResultNotAllowed) => "Secret",
                    Err(RuntimeError::IpcPayloadSizeExceeded { size, max: limit })
                        if limit == max && size == max + 1 =>
                    {
                        "TooLarge"
                    }
                    other => {
                        return Err(TestCaseError::fail(format!(
                            "{channel} {fault} {phase}: {other:?}"
                        )));
                    }
                };
                let after = journal.snapshot().map_err(TestCaseError::fail)?;
                let pending = shard.lookup_pending_ask_ticket(run, step);
                let effects = if phase == 1 {
                    let value = postcard::to_allocvec(&SlotValue::I64(77))
                        .map_err(|e| TestCaseError::fail(e.to_string()))?;
                    let expected = [
                        E::SlotWritten {
                            run,
                            slot,
                            value,
                            taint: Taint::Clean,
                            extra: None,
                        },
                        E::AskAnswered { run, step, slot },
                        E::StepSucceeded {
                            run,
                            step,
                            output: slot,
                            attempt: 1,
                        },
                        E::StepStarted {
                            run,
                            step: StepIdx::new(3),
                            attempt: 1,
                        },
                        E::StepSucceeded {
                            run,
                            step: StepIdx::new(3),
                            output: SlotIdx::ZERO,
                            attempt: 1,
                        },
                        E::StepStarted {
                            run,
                            step: StepIdx::new(4),
                            attempt: 1,
                        },
                        E::StepSucceeded {
                            run,
                            step: StepIdx::new(4),
                            output: SlotIdx::ZERO,
                            attempt: 1,
                        },
                        E::RunFinished {
                            run,
                            result: slot,
                            attempt: 1,
                        },
                    ];
                    proptest::prop_assert_eq!(after.get(..before.len()), Some(before.as_slice()));
                    proptest::prop_assert_eq!(after.get(before.len()..), Some(expected.as_slice()));
                    proptest::prop_assert!(shard.run_state_get(run).is_none());
                    "W2=77,A2,Y2:2,B3,Y3:0,B4,Y4:0,Done2"
                } else {
                    proptest::prop_assert_eq!(after, before);
                    proptest::prop_assert_eq!(
                        shard.run_state_get(run).map(|s| &s.frame),
                        frame.as_ref()
                    );
                    proptest::prop_assert_eq!(shard.pending_timer_clone(), timers);
                    proptest::prop_assert_eq!(shard.counters().snapshot(), counters);
                    proptest::prop_assert_eq!(
                        shard.journal_sequences.get(&run).copied(),
                        previous_seq
                    );
                    let mut expected = trace;
                    if channel == "Ipc" && result == "Ok" && answer.ticket.run == run {
                        expected.push(TraceEvent::CommandDropped { run });
                    }
                    proptest::prop_assert_eq!(
                        shard
                            .trace_ring()
                            .snapshot_for_run(run, shard.trace_ring().capacity()),
                        expected
                    );
                    "-,-,-,-,-,-,-,-"
                };
                let completed = shard.counters().snapshot().runs_completed;
                let boolean = |b| if b { "TRUE" } else { "FALSE" };
                let row = format!(
                    "{channel}|{fault}|{phase}|{result}|{}|{}|{completed}|{effects}",
                    boolean(pending.is_some()),
                    boolean(shard.pending_timer_count() == 1)
                );
                proptest::prop_assert!(rows.remove(row.as_str()), "unmodeled ask commit: {}", row);
                proptest::prop_assert_eq!(pending, (phase == 0).then_some(ticket));
                proptest::prop_assert_eq!(shard.pending_timer_count(), usize::from(phase == 0));
                let batches = journal
                    .batches
                    .lock()
                    .map_err(|_| TestCaseError::fail("journal poisoned"))?;
                let suffix = batches
                    .iter()
                    .copied()
                    .filter(|(s, _)| s.get() >= seq.get())
                    .collect::<Vec<_>>();
                let expected = if phase == 0 {
                    vec![]
                } else {
                    vec![(seq, 3), (EventSeq::new(seq.get() + 3), 5)]
                };
                proptest::prop_assert_eq!(suffix, expected);
            }
        }
    }
    proptest::prop_assert!(rows.is_empty(), "missing deliveries: {:?}", rows);
    Ok(())
}
