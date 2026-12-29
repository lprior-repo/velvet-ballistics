#[cfg(not(kani))]
struct StopJournal {
    accepted: crate::journal::VolatileRuntimeJournal,
    attempted: std::sync::Mutex<Option<(Vec<RuntimeJournalEvent>, vb_storage::EventSeq)>>,
    refuse: std::sync::atomic::AtomicBool,
}

#[cfg(not(kani))]
impl crate::journal::RuntimeJournal for StopJournal {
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
        if events.iter().any(|event| {
            matches!(
                event,
                RuntimeJournalEvent::RunCancelled { .. } | RuntimeJournalEvent::RunKilled { .. }
            )
        }) {
            let mut attempted = self
                .attempted
                .lock()
                .map_err(|_| RuntimeError::JournalPoisoned)?;
            if attempted.replace((events.to_vec(), seq)).is_some() {
                return Err(RuntimeError::UnsupportedOperation {
                    operation: "duplicate_cancel_kill_attempt",
                });
            }
            if self.refuse.load(std::sync::atomic::Ordering::Relaxed) {
                return Err(RuntimeError::UnsupportedOperation {
                    operation: "test_cancel_kill_refusal",
                });
            }
        }
        crate::journal::RuntimeJournal::append_sequenced_batch(&self.accepted, events, seq)
    }
    fn probe(&self) -> crate::RuntimeResult<()> {
        Ok(())
    }
}

#[cfg(not(kani))]
#[test]
fn cancel_kill_append_refusal_preserves_ticket_and_retained_identity()
-> proptest::test_runner::TestCaseResult {
    for kill in [false, true] {
        let journal = std::sync::Arc::new(StopJournal {
            accepted: crate::journal::VolatileRuntimeJournal::new(),
            attempted: std::sync::Mutex::new(None),
            refuse: std::sync::atomic::AtomicBool::new(true),
        });
        let shared: SharedRuntimeJournal = journal.clone();
        let mut config = small_config();
        config.max_active_runs = 1;
        let mut shard = Shard::new_with_journal(config, shared)?;
        let retained = RunId::new(50_141);
        let run = RunId::new(50_142);
        shard.checked_out_run_insert(retained)?;
        shard.terminal_runs_insert(retained)?;
        let workflow = require_workflow("cancel-kill-refusal", suspended_workflow())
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
        let state = shard
            .run_state_get(run)
            .ok_or_else(|| proptest::test_runner::TestCaseError::fail("missing before state"))?;
        let attempt = state.run_attempt.get();
        let terminal = if kill {
            RuntimeJournalEvent::RunKilled { run, attempt }
        } else {
            RuntimeJournalEvent::RunCancelled {
                run,
                reason: Some(String::from("operator cancellation")),
                attempt,
            }
        };
        let expected_events = vec![RuntimeJournalEvent::ActionAbandoned { ticket }, terminal];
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

        proptest::prop_assert_eq!(
            if kill {
                shard.handle_kill(run, None)
            } else {
                shard.handle_cancel(run, Some(String::from("operator cancellation")))
            },
            Err(RuntimeError::UnsupportedOperation {
                operation: "test_cancel_kill_refusal",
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

#[cfg(not(kani))]
#[test]
fn cancel_and_kill_remove_fencing_token_entries() -> proptest::test_runner::TestCaseResult {
    for kill in [false, true] {
        let mut shard = Shard::new(small_config())?;
        let run = RunId::new(if kill { 50_151 } else { 50_152 });
        let workflow = require_workflow("cancel-kill-fencing-cleanup", suspended_workflow())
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
        let wrong_token = ticket.fencing_token.saturating_add(1);
        proptest::prop_assert!(ticket.fencing_token > 0);
        proptest::prop_assert!(!shard.fencing_tokens.accepts(run, wrong_token));

        let result = if kill {
            shard.handle_kill(run, None)
        } else {
            shard.handle_cancel(run, None)
        };
        proptest::prop_assert_eq!(result, Ok(()));
        proptest::prop_assert!(shard.fencing_tokens.accepts(run, wrong_token));
    }
    Ok(())
}

#[cfg(not(kani))]
#[test]
fn tenant_submissions_validate_inputs_and_probe_journal_at_enqueue()
-> proptest::test_runner::TestCaseResult {
    struct UnhealthyProbeJournal;
    impl crate::journal::RuntimeJournal for UnhealthyProbeJournal {
        fn durability_profile(&self) -> Option<vb_storage::DurabilityProfile> {
            Some(vb_storage::DurabilityProfile::Volatile)
        }
        fn append(&self, _event: RuntimeJournalEvent) -> crate::RuntimeResult<()> {
            Ok(())
        }
        fn append_sequenced_batch(
            &self,
            _events: &[RuntimeJournalEvent],
            _start_seq: vb_storage::EventSeq,
        ) -> crate::RuntimeResult<()> {
            Ok(())
        }
        fn probe(&self) -> crate::RuntimeResult<()> {
            Err(RuntimeError::JournalPoisoned)
        }
    }

    let required_workflow = require_workflow("tenant-enqueue-inputs", suspended_workflow())
        .map_err(proptest::test_runner::TestCaseError::fail)?;
    let no_input_workflow = require_workflow("tenant-enqueue-no-input", finished_workflow())
        .map_err(proptest::test_runner::TestCaseError::fail)?;
    let tenant = vb_core::ids::TenantId::new(501);

    let healthy = Shard::new(small_config())?;
    let missing_scoped = healthy.enqueue(ShardCommand::SubmitTenantScoped {
        run: RunId::new(50_161),
        workflow: required_workflow.clone(),
        caps: CapabilitySet::empty(),
        tenant,
    });
    proptest::prop_assert_eq!(
        missing_scoped,
        Err(RuntimeError::UnsupportedOperation {
            operation: "input_schema_mismatch"
        })
    );
    let missing_with_inputs = healthy.enqueue(ShardCommand::SubmitTenantWithInputsAndContracts {
        run: RunId::new(50_162),
        workflow: required_workflow.clone(),
        inputs: Box::default(),
        caps: CapabilitySet::empty(),
        action_contracts: Box::default(),
        tenant,
    });
    proptest::prop_assert_eq!(
        missing_with_inputs,
        Err(RuntimeError::UnsupportedOperation {
            operation: "input_schema_mismatch"
        })
    );
    proptest::prop_assert_eq!(healthy.command_queue_len(), 0);
    proptest::prop_assert_eq!(healthy.global_cost_usage(), 0);

    let shared: SharedRuntimeJournal = std::sync::Arc::new(UnhealthyProbeJournal);
    let unhealthy = Shard::new_with_journal(small_config(), shared)?;
    proptest::prop_assert_eq!(
        unhealthy.enqueue(ShardCommand::SubmitTenantScoped {
            run: RunId::new(50_163),
            workflow: no_input_workflow,
            caps: CapabilitySet::empty(),
            tenant,
        }),
        Err(RuntimeError::JournalPoisoned)
    );
    proptest::prop_assert_eq!(
        unhealthy.enqueue(ShardCommand::SubmitTenantWithInputsAndContracts {
            run: RunId::new(50_164),
            workflow: required_workflow,
            inputs: Box::from([(SlotIdx::ZERO, SlotValue::I64(0))]),
            caps: CapabilitySet::empty(),
            action_contracts: Box::default(),
            tenant,
        }),
        Err(RuntimeError::JournalPoisoned)
    );
    proptest::prop_assert_eq!(unhealthy.command_queue_len(), 0);
    proptest::prop_assert_eq!(unhealthy.global_cost_usage(), 0);
    Ok(())
}
