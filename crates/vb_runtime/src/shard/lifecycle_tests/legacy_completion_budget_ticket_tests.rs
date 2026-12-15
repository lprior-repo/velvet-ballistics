#[cfg(not(kani))]
#[test]
fn legacy_completion_budget_fallback_preserves_ticket_until_commit()
-> proptest::test_runner::TestCaseResult {
    struct LegacyCompletionBudgetJournal {
        refuse: bool,
        accepted: crate::journal::VolatileRuntimeJournal,
        attempted: std::sync::Mutex<Option<(Vec<RuntimeJournalEvent>, vb_storage::EventSeq)>>,
    }
    impl crate::journal::RuntimeJournal for LegacyCompletionBudgetJournal {
        fn durability_profile(&self) -> Option<vb_storage::DurabilityProfile> {
            Some(vb_storage::DurabilityProfile::Volatile)
        }
        fn append(&self, event: RuntimeJournalEvent) -> crate::RuntimeResult<()> {
            self.append_sequenced_batch(&[event], vb_storage::EventSeq::ZERO)
        }
        fn append_sequenced(
            &self,
            event: RuntimeJournalEvent,
            seq: vb_storage::EventSeq,
        ) -> crate::RuntimeResult<()> {
            self.append_sequenced_batch(&[event], seq)
        }
        fn append_sequenced_batch(
            &self,
            events: &[RuntimeJournalEvent],
            seq: vb_storage::EventSeq,
        ) -> crate::RuntimeResult<()> {
            if events
                .iter()
                .any(|event| matches!(event, RuntimeJournalEvent::RunFailed { .. }))
            {
                let mut attempted = self
                    .attempted
                    .lock()
                    .map_err(|_| RuntimeError::JournalPoisoned)?;
                *attempted = Some((events.to_vec(), seq));
                if self.refuse {
                    return Err(RuntimeError::UnsupportedOperation {
                        operation: "test_legacy_completion_budget_refusal",
                    });
                }
            }
            crate::journal::RuntimeJournal::append_sequenced_batch(&self.accepted, events, seq)
        }
        fn probe(&self) -> crate::RuntimeResult<()> {
            Ok(())
        }
    }

    for refuse in [true, false] {
        let journal = std::sync::Arc::new(LegacyCompletionBudgetJournal {
            refuse,
            accepted: crate::journal::VolatileRuntimeJournal::new(),
            attempted: std::sync::Mutex::new(None),
        });
        let shared: SharedRuntimeJournal = journal.clone();
        let mut config = small_config();
        config.max_active_runs = 1;
        let mut shard = Shard::new_with_journal(config, shared)?;
        let retained = RunId::new(50_161);
        let run = RunId::new(50_162);
        shard.checked_out_run_insert(retained)?;
        shard.terminal_runs_insert(retained)?;
        let workflow = require_workflow("legacy-completion-budget-ticket", suspended_workflow())
            .map_err(proptest::test_runner::TestCaseError::fail)?;
        submit_run(
            &mut shard,
            run,
            workflow,
            &[(SlotIdx::ZERO, SlotValue::I64(0))],
        );
        let ticket = shard.pending_action_get(run).ok_or_else(|| {
            proptest::test_runner::TestCaseError::fail("missing issued pending ticket")
        })?;
        proptest::prop_assert_eq!(shard.require_pending_action_ownership(ticket), Ok(()));
        {
            let state = shard
                .run_state_get_mut(run)
                .ok_or_else(|| proptest::test_runner::TestCaseError::fail("missing active run"))?;
            state.admission = Some(crate::admission::RunAdmission::with_budget(
                state.workflow.digest(),
                run,
                CapabilitySet::empty(),
                vb_core::RuntimePolicy::Relaxed,
                journal_bytes_budget(1),
            ));
            state.journal_bytes_written = 0;
        }
        let state = shard
            .run_state_get(run)
            .ok_or_else(|| proptest::test_runner::TestCaseError::fail("missing before state"))?;
        proptest::prop_assert!(
            shard.command_journal_bytes_exceeds(
                state,
                &[RuntimeJournalEvent::StepSucceeded {
                    run,
                    step: ticket.step,
                    output: SlotIdx::ZERO,
                    attempt: ticket.attempt,
                },]
            )?,
            "assertion failed: {}",
            stringify!(shard.command_journal_bytes_exceeds(
                state,
                &[RuntimeJournalEvent::StepSucceeded {
                    run,
                    step: ticket.step,
                    output: SlotIdx::ZERO,
                    attempt: ticket.attempt,
                },]
            )?)
        );
        let attempt = state.run_attempt.get();
        let expected_events = vec![RuntimeJournalEvent::RunFailed { run, attempt }];
        let before = state.clone();
        let pending = shard.pending_action_clone();
        let seq = shard.journal_sequence_for(run);
        let quota = shard.charged_quotas.clone();
        let usage = shard.usage_snapshot();
        let global = shard.global_cost_usage();
        let counters = shard.counters().snapshot();
        let trace = shard
            .trace_ring()
            .snapshot_for_run(run, shard.trace_ring().capacity());
        let runtime = shard.runtime_state_get(run);
        let accepted = journal.accepted.snapshot()?;
        proptest::prop_assert!(
            journal
                .attempted
                .lock()
                .map_err(|_| "attempt lock poisoned")
                .map_err(proptest::test_runner::TestCaseError::fail)?
                .is_none()
        );

        let result = shard.handle_legacy_action_completion(run, ticket.step);
        if !refuse {
            proptest::prop_assert_eq!(result, Ok(()));
            proptest::prop_assert_eq!(shard.pending_action_get(run), None);
            proptest::prop_assert!(!shard.run_state_contains(run));
            proptest::prop_assert!(!shard.checked_out_run_contains(run));
            proptest::prop_assert!(shard.terminal_runs_contains(run));
            proptest::prop_assert_eq!(shard.runtime_state_get(run), None);
            proptest::prop_assert!(!shard.charged_quotas.contains_key(&run));
            proptest::prop_assert_eq!(shard.journal_seq_get(run), None);
            let attempted = journal
                .attempted
                .lock()
                .map_err(|_| "attempt lock poisoned")
                .map_err(proptest::test_runner::TestCaseError::fail)?
                .clone();
            proptest::prop_assert_eq!(attempted.as_ref(), Some(&(expected_events, seq)));
            continue;
        }
        proptest::prop_assert_eq!(
            result,
            Err(RuntimeError::UnsupportedOperation {
                operation: "test_legacy_completion_budget_refusal",
            })
        );
        let attempted = journal
            .attempted
            .lock()
            .map_err(|_| "attempt lock poisoned")
            .map_err(proptest::test_runner::TestCaseError::fail)?
            .clone();
        proptest::prop_assert_eq!(attempted.as_ref(), Some(&(expected_events, seq)));
        proptest::prop_assert_eq!(journal.accepted.snapshot()?, accepted);
        proptest::prop_assert_eq!(shard.run_state_get(run), Some(&before));
        proptest::prop_assert_eq!(shard.pending_action_clone(), pending);
        proptest::prop_assert_eq!(shard.require_pending_action_ownership(ticket), Ok(()));
        proptest::prop_assert_eq!(shard.journal_seq_get(run), Some(seq));
        proptest::prop_assert_eq!(&shard.charged_quotas, &quota);
        proptest::prop_assert_eq!(shard.usage_snapshot(), usage);
        proptest::prop_assert_eq!(shard.global_cost_usage(), global);
        proptest::prop_assert_eq!(shard.counters().snapshot(), counters);
        proptest::prop_assert_eq!(
            shard
                .trace_ring()
                .snapshot_for_run(run, shard.trace_ring().capacity()),
            trace
        );
        proptest::prop_assert_eq!(shard.runtime_state_get(run), runtime);
        proptest::prop_assert!(!shard.checked_out_run_contains(run));
        proptest::prop_assert_eq!(shard.active_run_count(), 1);
        proptest::prop_assert!(shard.terminal_runs_contains(retained));
        proptest::prop_assert!(!shard.terminal_runs_contains(run));
    }
    Ok(())
}
