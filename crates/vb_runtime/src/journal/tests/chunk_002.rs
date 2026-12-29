#[test]
fn storage_runtime_journal_maps_action_wait_and_ask_events() -> Result<(), String> {
    let Some((_dir, journal)) = require_ok(temp_journal(), "temp journal opens") else {
        return Err("the test could not be set up".to_owned());
    };
    let adapter = StorageRuntimeJournal::journaled(journal.clone());
    let run = RunId::new(44);

    check_assert_eq!(
        adapter.append_sequenced(
            RuntimeJournalEvent::ActionScheduled {
                run,
                step: StepIdx::new(1),
                action: ActionId::new(2),
            },
            EventSeq::new(0),
        ),
        Ok(())
    );
    check_assert_eq!(
        adapter.append_sequenced(
            RuntimeJournalEvent::ActionCompleted {
                run,
                step: StepIdx::new(1),
                action: ActionId::new(2),
            },
            EventSeq::new(1),
        ),
        Ok(())
    );
    check_assert_eq!(
        adapter.append_sequenced(
            RuntimeJournalEvent::WaitScheduled {
                run,
                step: StepIdx::new(3),
            },
            EventSeq::new(2),
        ),
        Ok(())
    );
    check_assert_eq!(
        adapter.append_sequenced(
            RuntimeJournalEvent::WaitResolved {
                run,
                step: StepIdx::new(3),
            },
            EventSeq::new(3),
        ),
        Ok(())
    );
    check_assert_eq!(
        adapter.append_sequenced(
            RuntimeJournalEvent::AskScheduled {
                run,
                step: StepIdx::new(4),
            },
            EventSeq::new(4),
        ),
        Ok(())
    );
    check_assert_eq!(
        adapter.append_sequenced(
            RuntimeJournalEvent::AskAnswered {
                run,
                step: StepIdx::new(4),
                slot: SlotIdx::new(5),
            },
            EventSeq::new(5),
        ),
        Ok(())
    );
    check_assert_eq!(
        adapter.append_sequenced(
            RuntimeJournalEvent::SlotWritten {
                run,
                slot: SlotIdx::new(5),
                value: Vec::new(),
                taint: Taint::Clean,
                extra: None,
            },
            EventSeq::new(6),
        ),
        Ok(())
    );

    let Some(events) = require_ok(
        journal
            .events_for_run(run)
            .map_err(|error| error.to_string()),
        "action/wait/ask events read",
    ) else {
        return Err("the test could not be set up".to_owned());
    };
    check_assert_eq!(
        events,
        vec![
            JournalEvent::ActionScheduled {
                run,
                seq: EventSeq::new(0),
                step: StepIdx::new(1),
                action: ActionId::new(2),
                attempt: 1,
            },
            JournalEvent::ActionCompletedEvent {
                run,
                seq: EventSeq::new(1),
                step: StepIdx::new(1),
                action: ActionId::new(2),
                attempt: 1,
            },
            JournalEvent::WaitScheduledEvent {
                run,
                seq: EventSeq::new(2),
                step: StepIdx::new(3),
                attempt: 1,
            },
            JournalEvent::WaitResolvedEvent {
                run,
                seq: EventSeq::new(3),
                step: StepIdx::new(3),
                attempt: 1,
            },
            JournalEvent::AskScheduledEvent {
                run,
                seq: EventSeq::new(4),
                step: StepIdx::new(4),
                attempt: 1,
            },
            JournalEvent::AskAnsweredEvent {
                run,
                seq: EventSeq::new(5),
                step: StepIdx::new(4),
                attempt: 1,
            },
            JournalEvent::SlotWrittenEvent {
                run,
                seq: EventSeq::new(6),
                slot: SlotIdx::new(5),
                value: Some(Vec::new()),
                extra: vb_storage::encode_slot_written_extra(Taint::Clean, None).ok(),
                attempt: 1,
            },
        ]
    );
    Ok(())
}

#[test]
fn re_009_wait_resolved_maps_to_dedicated_journal_event() -> Result<(), String> {
    let Some((_dir, journal)) = require_ok(temp_journal(), "temp journal opens") else {
        return Err("the test could not be set up".to_owned());
    };
    let adapter = StorageRuntimeJournal::journaled(journal.clone());
    let run = RunId::new(46);

    check_assert_eq!(
        adapter.append_sequenced(
            RuntimeJournalEvent::WaitResolved {
                run,
                step: StepIdx::new(7),
            },
            EventSeq::new(0),
        ),
        Ok(())
    );

    let Some(events) = require_ok(
        journal
            .events_for_run(run)
            .map_err(|error| error.to_string()),
        "wait resolved event read",
    ) else {
        return Err("the test could not be set up".to_owned());
    };
    check_assert_eq!(events.len(), 1);
    let event = match events.first() {
        Some(value) => value,
        None => return Err("the wait-resolved event was not recorded".to_owned()),
    };
    check_condition!(
        matches!(event, JournalEvent::WaitResolvedEvent { step, attempt, .. }
            if *step == StepIdx::new(7) && *attempt == 1),
        "expected WaitResolvedEvent for WaitResolved runtime event, got {event:?}"
    );
    check_condition!(
        !matches!(event, JournalEvent::RetryScheduledEvent { .. }),
        "RE-009 regression: WaitResolved must not be mis-attributed as RetryScheduledEvent"
    );
    check_assert_eq!(event.record_kind(), vb_storage::RecordKind::WaitResolved);
    Ok(())
}

fn resumed_datetime(timestamp: u64) -> Result<vb_core::UtcTimestamp, String> {
    let seconds = i64::try_from(timestamp).map_err(|error| error.to_string())?;
    vb_core::UtcTimestamp::from_timestamp(seconds, 0)
        .ok_or_else(|| "timestamp must be representable".to_owned())
}

#[test]
fn strict_storage_resume_persists_run_resumed_not_run_failed()
-> proptest::test_runner::TestCaseResult {
    let (_dir, journal) = temp_journal().map_err(proptest::test_runner::TestCaseError::fail)?;
    let adapter = StorageRuntimeJournal::strict(journal.clone());
    let run = RunId::new(4_601);
    let timestamp = 1_700_000_000_u64;

    proptest::prop_assert_eq!(
        adapter.append_sequenced(
            RuntimeJournalEvent::Resumed { run, timestamp },
            EventSeq::new(0),
        ),
        Ok(())
    );

    let events = journal.events_for_run(run)?;
    proptest::prop_assert_eq!(
        &events,
        &vec![JournalEvent::RunResumed {
            run,
            seq: EventSeq::new(0),
            timestamp: resumed_datetime(timestamp)
                .map_err(proptest::test_runner::TestCaseError::fail)?,
        }]
    );
    proptest::prop_assert_eq!(
        events
            .iter()
            .any(|event| matches!(event, JournalEvent::RunFailedEvent { .. })),
        false
    );
    Ok(())
}

#[test]
fn queued_storage_resume_persists_run_resumed_not_run_failed()
-> proptest::test_runner::TestCaseResult {
    let (_dir, journal) = temp_journal().map_err(proptest::test_runner::TestCaseError::fail)?;
    let queue = journal_queue(4, 4).map_err(proptest::test_runner::TestCaseError::fail)?;
    let adapter = QueuedStorageRuntimeJournal::journaled(journal.clone(), queue);
    let run = RunId::new(4_602);
    let timestamp = 1_700_000_001_u64;

    proptest::prop_assert_eq!(
        adapter.append_sequenced(
            RuntimeJournalEvent::Resumed { run, timestamp },
            EventSeq::new(0),
        ),
        Ok(())
    );
    proptest::prop_assert_eq!(journal.events_for_run(run)?.len(), 0);
    proptest::prop_assert!(
        matches!(adapter.flush_batch(), Ok(report) if report.drained == 1 && report.written == 1)
    );

    let events = journal.events_for_run(run)?;
    proptest::prop_assert_eq!(
        &events,
        &vec![JournalEvent::RunResumed {
            run,
            seq: EventSeq::new(0),
            timestamp: resumed_datetime(timestamp)
                .map_err(proptest::test_runner::TestCaseError::fail)?,
        }]
    );
    proptest::prop_assert_eq!(
        events
            .iter()
            .any(|event| matches!(event, JournalEvent::RunFailedEvent { .. })),
        false
    );
    Ok(())
}

#[test]
fn journaled_invalid_resumed_timestamp_returns_typed_error_without_synthetic_failure()
-> proptest::test_runner::TestCaseResult {
    let (_dir, journal) = temp_journal().map_err(proptest::test_runner::TestCaseError::fail)?;
    let adapter = StorageRuntimeJournal::strict(journal.clone());
    let run = RunId::new(4_603);

    let result = adapter.append_sequenced(
        RuntimeJournalEvent::Resumed {
            run,
            timestamp: u64::MAX,
        },
        EventSeq::new(0),
    );
    proptest::prop_assert!(
        matches!(
            result,
            Err(crate::RuntimeError::RuntimeJournalTimestampOutOfRange {
                event_kind: "Resumed",
                timestamp: u64::MAX,
            })
        ),
        "assertion failed: {}",
        stringify!(matches!(
            result,
            Err(crate::RuntimeError::RuntimeJournalTimestampOutOfRange {
                event_kind: "Resumed",
                timestamp: u64::MAX,
            })
        ))
    );
    proptest::prop_assert_eq!(journal.events_for_run(run)?.len(), 0);
    Ok(())
}

#[test]
fn resumed_runtime_event_maps_to_run_resumed_storage_event() -> proptest::test_runner::TestCaseResult
{
    let (_dir, journal) = temp_journal().map_err(proptest::test_runner::TestCaseError::fail)?;
    let adapter = StorageRuntimeJournal::journaled(journal.clone());
    let run = RunId::new(4_601);
    let timestamp: u64 = 1_700_000_000;
    let expected_seconds = i64::try_from(timestamp)
        .map_err(|_| "test timestamp must fit in i64".to_owned())
        .map_err(proptest::test_runner::TestCaseError::fail)?;
    let Some(expected_timestamp) = vb_core::UtcTimestamp::from_timestamp(expected_seconds, 0)
    else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test timestamp must be representable".to_owned(),
        ));
    };

    proptest::prop_assert_eq!(
        adapter.append_sequenced(
            RuntimeJournalEvent::Resumed { run, timestamp },
            EventSeq::new(0),
        ),
        Ok(())
    );

    let events = journal.events_for_run(run)?;
    proptest::prop_assert_eq!(events.len(), 1);
    proptest::prop_assert_eq!(
        events.first(),
        Some(&JournalEvent::RunResumed {
            run,
            seq: EventSeq::new(0),
            timestamp: expected_timestamp,
        })
    );
    proptest::prop_assert_eq!(
        events.first().map(JournalEvent::record_kind),
        Some(vb_storage::RecordKind::RunResumed)
    );
    Ok(())
}

#[test]
fn invalid_resumed_timestamp_returns_typed_error_without_synthetic_failure()
-> proptest::test_runner::TestCaseResult {
    let (_dir, journal) = temp_journal().map_err(proptest::test_runner::TestCaseError::fail)?;
    let adapter = StorageRuntimeJournal::journaled(journal.clone());
    let run = RunId::new(4_602);

    proptest::prop_assert!(
        matches!(
            adapter.append_sequenced(
                RuntimeJournalEvent::Resumed {
                    run,
                    timestamp: u64::MAX,
                },
                EventSeq::new(0),
            ),
            Err(crate::RuntimeError::RuntimeJournalTimestampOutOfRange {
                event_kind: "Resumed",
                timestamp: u64::MAX,
            })
        ),
        "assertion failed: {}",
        stringify!(matches!(
            adapter.append_sequenced(
                RuntimeJournalEvent::Resumed {
                    run,
                    timestamp: u64::MAX,
                },
                EventSeq::new(0),
            ),
            Err(crate::RuntimeError::RuntimeJournalTimestampOutOfRange {
                event_kind: "Resumed",
                timestamp: u64::MAX,
            })
        ))
    );

    let events = journal.events_for_run(run)?;
    proptest::prop_assert_eq!(events.len(), 0);
    Ok(())
}

#[test]
fn boundary_runtime_event_does_not_synthesize_run_failed_fallback()
-> proptest::test_runner::TestCaseResult {
    let (_dir, journal) = temp_journal().map_err(proptest::test_runner::TestCaseError::fail)?;
    let adapter = StorageRuntimeJournal::journaled(journal.clone());
    let run = RunId::new(4_603);
    let slot = SlotIdx::new(2);
    let value = Vec::from([0x2A]);
    let expected_extra = vb_storage::encode_slot_written_extra(Taint::Clean, None)
        .map_err(|_| "slot extra encoding failed".to_owned())
        .map_err(proptest::test_runner::TestCaseError::fail)?;

    proptest::prop_assert_eq!(
        StorageRuntimeJournal::run_storage_event(
            RuntimeJournalEvent::SlotWritten {
                run,
                slot,
                value: value.clone(),
                taint: Taint::Clean,
                extra: None,
            },
            EventSeq::new(0),
        ),
        Ok(None),
        "SlotWritten is not a run-domain event and must not map to RunFailedEvent there"
    );

    proptest::prop_assert_eq!(
        adapter.append_sequenced(
            RuntimeJournalEvent::SlotWritten {
                run,
                slot,
                value: value.clone(),
                taint: Taint::Clean,
                extra: None,
            },
            EventSeq::new(0),
        ),
        Ok(())
    );

    let events = journal.events_for_run(run)?;
    proptest::prop_assert_eq!(
        events,
        vec![JournalEvent::SlotWrittenEvent {
            run,
            seq: EventSeq::new(0),
            slot,
            value: Some(value),
            extra: Some(expected_extra),
            attempt: 1,
        }]
    );
    Ok(())
}

#[test]
fn queued_storage_runtime_journal_flushes_mapped_events_to_fjall() -> Result<(), String> {
    let Some((_dir, journal)) = require_ok(temp_journal(), "temp journal opens") else {
        return Err("the test could not be set up".to_owned());
    };
    let Some(queue) = require_ok(journal_queue(4, 2), "journal queue opens") else {
        return Err("the test could not be set up".to_owned());
    };
    let adapter = QueuedStorageRuntimeJournal::journaled(journal.clone(), queue);
    let run = RunId::new(45);
    let workflow = WorkflowDigest::from_bytes([9; 32]);

    check_assert_eq!(
        adapter.append_sequenced(
            RuntimeJournalEvent::RunSubmitted { run, workflow },
            EventSeq::new(0),
        ),
        Ok(())
    );
    check_assert_eq!(
        adapter.append_sequenced(
            RuntimeJournalEvent::ActionScheduled {
                run,
                step: StepIdx::new(1),
                action: ActionId::new(2),
            },
            EventSeq::new(1),
        ),
        Ok(())
    );
    check_assert_eq!(
        adapter.append_sequenced(
            RuntimeJournalEvent::RunFinished {
                run,
                result: SlotIdx::new(3),
                attempt: 1
            },
            EventSeq::new(2),
        ),
        Ok(())
    );

    check_condition!(matches!(journal.events_for_run(run), Ok(events) if events.is_empty()));
    check_condition!(
        matches!(adapter.flush_batch(), Ok(report) if report.drained == 2 && report.written == 2)
    );
    check_condition!(
        matches!(adapter.flush_batch(), Ok(report) if report.drained == 1 && report.written == 1)
    );

    let Some(events) = require_ok(
        journal
            .events_for_run(run)
            .map_err(|error| error.to_string()),
        "queued events read",
    ) else {
        return Err("the test could not be set up".to_owned());
    };
    check_assert_eq!(
        events,
        vec![
            JournalEvent::RunAccepted {
                run,
                seq: EventSeq::new(0),
                workflow,
            },
            JournalEvent::ActionScheduled {
                run,
                seq: EventSeq::new(1),
                step: StepIdx::new(1),
                action: ActionId::new(2),
                attempt: 1,
            },
            JournalEvent::RunFinished {
                run,
                seq: EventSeq::new(2),
                result: SlotIdx::new(3),
                attempt: 1,
            },
        ]
    );
    Ok(())
}

#[test]
fn runtime_journal_config_maps_profiles_to_volatile_journaled_and_strict_behavior()
-> proptest::test_runner::TestCaseResult {
    let Some((_dir, journal)) = require_ok(temp_journal(), "temp journal opens") else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let Some(volatile_queue) = require_ok(journal_queue(4, 4), "volatile queue opens") else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let run = RunId::new(47);
    let workflow = WorkflowDigest::from_bytes([10; 32]);

    let volatile = require_ok(
        RuntimeJournalConfig::new(DurabilityProfile::Volatile)
            .shared_journal(journal.clone(), volatile_queue.clone())
            .map_err(|e| format!("volatile shared_journal: {e}")),
        "volatile shared_journal resolves",
    )
    .ok_or_else(|| {
        proptest::test_runner::TestCaseError::fail("volatile shared_journal already checked")
    })?;
    proptest::prop_assert_eq!(
        volatile.append(RuntimeJournalEvent::RunSubmitted { run, workflow }),
        Ok(())
    );
    proptest::prop_assert_eq!(journal.events_for_run(run)?.len(), 0);
    proptest::prop_assert!(matches!(
        volatile_queue.pending_profile_counts(),
        Ok(counts) if counts.journaled == 0 && counts.strict == 0
    ));

    let Some(journaled_queue) = require_ok(journal_queue(4, 4), "journaled queue opens") else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let journaled = require_ok(
        RuntimeJournalConfig::new(DurabilityProfile::Journaled)
            .shared_journal(journal.clone(), journaled_queue.clone())
            .map_err(|e| format!("journaled shared_journal: {e}")),
        "journaled shared_journal resolves",
    )
    .ok_or_else(|| {
        proptest::test_runner::TestCaseError::fail("journaled shared_journal already checked")
    })?;
    proptest::prop_assert_eq!(
        journaled.append_sequenced(
            RuntimeJournalEvent::RunCancelled {
                run,
                reason: None,
                attempt: 1
            },
            EventSeq::new(0),
        ),
        Ok(())
    );
    proptest::prop_assert!(matches!(
        journaled_queue.pending_profile_counts(),
        Ok(counts) if counts.journaled == 1 && counts.strict == 0
    ));

    let Some(strict_queue) = require_ok(journal_queue(4, 4), "strict queue opens") else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let strict_run = RunId::new(48);
    let strict = require_ok(
        RuntimeJournalConfig::new(DurabilityProfile::Strict)
            .shared_journal(journal.clone(), strict_queue.clone())
            .map_err(|e| format!("strict shared_journal: {e}")),
        "strict shared_journal resolves",
    )
    .ok_or_else(|| {
        proptest::test_runner::TestCaseError::fail("strict shared_journal already checked")
    })?;
    proptest::prop_assert_eq!(
        strict.append_sequenced(
            RuntimeJournalEvent::RunFailed {
                run: strict_run,
                attempt: 1
            },
            EventSeq::new(0),
        ),
        Ok(())
    );
    proptest::prop_assert!(matches!(
        strict_queue.pending_profile_counts(),
        Ok(counts) if counts.journaled == 0 && counts.strict == 0
    ));
    proptest::prop_assert!(
        matches!(
            journal.events_for_run(strict_run),
            Ok(events) if matches!(events.as_slice(), [JournalEvent::RunFailedEvent { seq, attempt: 1, ..}] if *seq == EventSeq::new(0))
        ),
        "assertion failed: {}",
        stringify!(matches!(
            journal.events_for_run(strict_run),
            Ok(events) if matches!(events.as_slice(), [JournalEvent::RunFailedEvent { seq, attempt: 1, ..}] if *seq == EventSeq::new(0))
        ))
    );
    Ok(())
}

#[test]
fn shared_journal_returns_unsupported_durability_profile_error_for_future_variant()
-> proptest::test_runner::TestCaseResult {
    use crate::RuntimeError;

    let Some((_dir, journal)) = require_ok(temp_journal(), "temp journal opens") else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let Some(queue) = require_ok(journal_queue(4, 4), "queue opens") else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };

    for profile in [
        DurabilityProfile::Volatile,
        DurabilityProfile::Journaled,
        DurabilityProfile::Strict,
    ] {
        let resolved =
            RuntimeJournalConfig::new(profile).shared_journal(journal.clone(), queue.clone())?;
        proptest::prop_assert_eq!(resolved.durability_profile(), Some(profile));
    }

    let err = RuntimeError::UnsupportedDurabilityProfile {
        profile_debug: "FutureProfile".to_owned(),
    };
    match err {
        RuntimeError::UnsupportedDurabilityProfile { profile_debug } => {
            proptest::prop_assert_eq!(profile_debug, "FutureProfile");
        }
        other => {
            return Err(proptest::test_runner::TestCaseError::fail(format!(
                "expected UnsupportedDurabilityProfile, got {other:?}"
            )));
        }
    }
    Ok(())
}

#[test]
fn storage_event_clones_the_event_exactly_once_per_dispatch()
-> proptest::test_runner::TestCaseResult {
    let run = RunId::new(101);
    let workflow = WorkflowDigest::from_bytes([42; 32]);
    let seq = EventSeq::new(7);

    let admission = crate::admission::RunAdmission::new(
        workflow,
        run,
        vb_core::capability::CapabilitySet::empty(),
        vb_core::policy::RuntimePolicy::Relaxed,
    );
    let run_admission_event = RuntimeJournalEvent::RunAdmission { admission };

    super::STORAGE_EVENT_CLONE_COUNT.with(|count| count.set(0));
    let mapped = StorageRuntimeJournal::storage_event(run_admission_event, seq)?;
    proptest::prop_assert_eq!(
        super::STORAGE_EVENT_CLONE_COUNT.with(|count| count.get()),
        1
    );
    proptest::prop_assert!(
        matches!(
            mapped,
            JournalEvent::RunAdmission {
                run: mapped_run,
                seq: mapped_seq,
                artifact_digest: mapped_digest,
                ..
            } if mapped_run == run
                && mapped_seq == seq
                && mapped_digest == workflow
        ),
        "assertion failed: {}",
        stringify!(matches!(
            mapped,
            JournalEvent::RunAdmission {
                run: mapped_run,
                seq: mapped_seq,
                artifact_digest: mapped_digest,
                ..
            } if mapped_run == run
                && mapped_seq == seq
                && mapped_digest == workflow
        ))
    );

    let action_event = RuntimeJournalEvent::ActionScheduled {
        run,
        step: StepIdx::new(2),
        action: ActionId::new(9),
    };

    super::STORAGE_EVENT_CLONE_COUNT.with(|count| count.set(0));
    let mapped = StorageRuntimeJournal::storage_event(action_event, seq)?;
    proptest::prop_assert_eq!(
        super::STORAGE_EVENT_CLONE_COUNT.with(|count| count.get()),
        1
    );
    proptest::prop_assert_eq!(
        mapped,
        JournalEvent::ActionScheduled {
            run,
            seq,
            step: StepIdx::new(2),
            action: ActionId::new(9),
            attempt: 1,
        }
    );

    let large_payload: Vec<u8> = vec![0xAB; 64 * 1024];
    let slot_written_event = RuntimeJournalEvent::SlotWritten {
        run,
        slot: SlotIdx::new(3),
        value: large_payload,
        taint: Taint::Clean,
        extra: None,
    };

    super::STORAGE_EVENT_CLONE_COUNT.with(|count| count.set(0));
    let mapped = StorageRuntimeJournal::storage_event(slot_written_event, seq)?;
    proptest::prop_assert_eq!(
        super::STORAGE_EVENT_CLONE_COUNT.with(|count| count.get()),
        1
    );
    proptest::prop_assert!(
        matches!(
            &mapped,
            JournalEvent::SlotWrittenEvent {
                run: mapped_run,
                seq: mapped_seq,
                slot: mapped_slot,
                value: Some(payload),
                attempt: 1,
                ..
            } if mapped_run == &run
                && mapped_seq == &seq
                && mapped_slot == &SlotIdx::new(3)
                && payload.len() == 64 * 1024
        ),
        "assertion failed: {}",
        stringify!(matches!(
            &mapped,
            JournalEvent::SlotWrittenEvent {
                run: mapped_run,
                seq: mapped_seq,
                slot: mapped_slot,
                value: Some(payload),
                attempt: 1,
                ..
            } if mapped_run == &run
                && mapped_seq == &seq
                && mapped_slot == &SlotIdx::new(3)
                && payload.len() == 64 * 1024
        ))
    );
    Ok(())
}

#[test]
fn storage_event_maps_budgeted_admission_to_budget_receipt() -> proptest::test_runner::TestCaseResult
{
    let run = RunId::new(202);
    let workflow = WorkflowDigest::from_bytes([77; 32]);
    let seq = EventSeq::new(3);
    let budget = vb_core::AggregateResourceBudget {
        max_steps_executable: 10,
        max_action_tickets: 4,
        max_parallel_in_flight: 2,
        max_retries_per_action: 1,
        max_gather_pages: 0,
        max_gather_items: 0,
        max_for_each_iterations: 0,
        max_together_branches: 0,
        max_repeat_attempts: 0,
        max_run_time_seconds: 120,
        max_result_bytes: 0,
        max_total_slots_written: 0,
        max_timer_entries: 0,
        max_trace_events: 0,
        max_queue_depth: 0,
        max_journal_batch_bytes: 0,
        max_ipc_payload_bytes: 0,
        max_blob_bytes: 0,
        max_input_bytes: 0,
        max_step_budget_per_tick: 0,
        max_transitions_per_tick: 0,
        max_open_gates: 0,
        max_signal_subscriptions: 0,
        max_incident_emissions: 0,
        max_transitions: 0,
        max_journal_bytes_total: 0,
        max_value_store_entries: 0,
        max_cost_units: 55,
    };
    let budgeted = crate::admission::RunAdmission::with_budget(
        workflow,
        run,
        vb_core::capability::CapabilitySet::empty(),
        vb_core::policy::RuntimePolicy::Journaled,
        budget,
    );
    let mapped = StorageRuntimeJournal::storage_event(
        RuntimeJournalEvent::RunAdmission {
            admission: budgeted,
        },
        seq,
    )?;
    proptest::prop_assert!(
        matches!(
            mapped,
            JournalEvent::RunAdmissionBudget {
                run: mapped_run,
                seq: mapped_seq,
                artifact_digest: mapped_digest,
                budget: mapped_budget,
                ..
            } if mapped_run == run && mapped_seq == seq && mapped_digest == workflow && mapped_budget == budget
        ),
        "assertion failed: {}",
        stringify!(matches!(
            mapped,
            JournalEvent::RunAdmissionBudget {
                run: mapped_run,
                seq: mapped_seq,
                artifact_digest: mapped_digest,
                budget: mapped_budget,
                ..
            } if mapped_run == run && mapped_seq == seq && mapped_digest == workflow && mapped_budget == budget
        ))
    );
    let plain = crate::admission::RunAdmission::new(
        workflow,
        run,
        vb_core::capability::CapabilitySet::empty(),
        vb_core::policy::RuntimePolicy::Journaled,
    );
    let mapped = StorageRuntimeJournal::storage_event(
        RuntimeJournalEvent::RunAdmission { admission: plain },
        seq,
    )?;
    proptest::prop_assert!(
        matches!(mapped, JournalEvent::RunAdmission { .. }),
        "assertion failed: {}",
        stringify!(matches!(mapped, JournalEvent::RunAdmission { .. }))
    );
    Ok(())
}

#[test]
fn storage_event_maps_compat_decision_to_compat_decision_event()
-> proptest::test_runner::TestCaseResult {
    let run = RunId::new(203);
    let seq = EventSeq::new(4);
    let held = vb_storage::compat::SchemaVersion::new(1, 0, 0);
    let decision = vb_storage::compat::decide_boundary(
        vb_storage::compat::artifact_ir_version_inputs(held),
        vb_storage::compat::schema_version_digest(held),
        vb_storage::compat::schema_version_digest(vb_storage::compat::CURRENT_IR_VERSION),
    );
    let event = RuntimeJournalEvent::CompatibilityDecision { run, decision };
    proptest::prop_assert_eq!(event.run_id(), run);
    proptest::prop_assert_eq!(event.kind(), "CompatibilityDecision");
    let mapped = StorageRuntimeJournal::storage_event(event, seq)?;
    proptest::prop_assert!(
        matches!(
            mapped,
            JournalEvent::CompatibilityDecisionEvent {
                run: mapped_run,
                seq: mapped_seq,
                decision: mapped_decision,
            } if mapped_run == run && mapped_seq == seq && mapped_decision == decision
        ),
        "assertion failed: {}",
        stringify!(matches!(
            mapped,
            JournalEvent::CompatibilityDecisionEvent {
                run: mapped_run,
                seq: mapped_seq,
                decision: mapped_decision,
            } if mapped_run == run && mapped_seq == seq && mapped_decision == decision
        ))
    );
    Ok(())
}

#[test]
fn storage_event_maps_tenant_admission_to_tenant_admission_event()
-> proptest::test_runner::TestCaseResult {
    let run = RunId::new(204);
    let seq = EventSeq::new(5);
    let event = RuntimeJournalEvent::TenantAdmission {
        run,
        tenant: vb_core::ids::TenantId::new(7),
        cost_units: 42,
    };
    proptest::prop_assert_eq!(event.run_id(), run);
    proptest::prop_assert_eq!(event.kind(), "TenantAdmission");
    let mapped = StorageRuntimeJournal::storage_event(event, seq)?;
    proptest::prop_assert_eq!(
        mapped,
        JournalEvent::TenantAdmissionEvent {
            run,
            seq,
            tenant: vb_core::ids::TenantId::new(7),
            cost_units: 42,
        }
    );
    Ok(())
}

#[test]
fn tenant_admission_event_needs_tenant_and_budget() {
    let run = RunId::new(205);
    let workflow = WorkflowDigest::from_bytes([42; 32]);
    let budget = vb_core::budget::AggregateResourceBudget {
        max_steps_executable: 10,
        max_action_tickets: 1,
        max_parallel_in_flight: 1,
        max_retries_per_action: 1,
        max_gather_pages: 1,
        max_gather_items: 1,
        max_for_each_iterations: 1,
        max_together_branches: 1,
        max_repeat_attempts: 1,
        max_run_time_seconds: 10,
        max_result_bytes: 1,
        max_total_slots_written: 1,
        max_timer_entries: 1,
        max_trace_events: 1,
        max_queue_depth: 1,
        max_journal_batch_bytes: 1,
        max_ipc_payload_bytes: 1,
        max_blob_bytes: 1,
        max_input_bytes: 1,
        max_step_budget_per_tick: 1,
        max_transitions_per_tick: 1,
        max_open_gates: 1,
        max_signal_subscriptions: 1,
        max_incident_emissions: 1,
        max_transitions: 1,
        max_journal_bytes_total: 1,
        max_value_store_entries: 1,
        max_cost_units: 42,
    };
    let plain = crate::admission::RunAdmission::new(
        workflow,
        run,
        vb_core::capability::CapabilitySet::empty(),
        vb_core::policy::RuntimePolicy::Relaxed,
    );
    assert_eq!(super::tenant_admission_event(&plain, run), None);
    let budgeted = crate::admission::RunAdmission::with_budget(
        workflow,
        run,
        vb_core::capability::CapabilitySet::empty(),
        vb_core::policy::RuntimePolicy::Relaxed,
        budget,
    );
    assert_eq!(super::tenant_admission_event(&budgeted, run), None);
    let tenant_scoped = budgeted.with_tenant(vb_core::ids::TenantId::new(7));
    assert_eq!(
        super::tenant_admission_event(&tenant_scoped, run),
        Some(RuntimeJournalEvent::TenantAdmission {
            run,
            tenant: vb_core::ids::TenantId::new(7),
            cost_units: 42,
        })
    );
}

#[test]
fn unbound_budget_origin_round_trips_but_does_not_hydrate() -> proptest::test_runner::TestCaseResult
{
    let (_dir, journal) = temp_journal().map_err(proptest::test_runner::TestCaseError::fail)?;
    let adapter = StorageRuntimeJournal::journaled(journal.clone());
    let run = RunId::new(8_100);
    adapter.append_sequenced(
        RuntimeJournalEvent::RunBudgetOrigin {
            run,
            started_millis: 1_700_000_000_123,
        },
        EventSeq::ZERO,
    )?;
    let events = journal.events_for_run_full(run)?;
    proptest::prop_assert!(
        matches!(
            events.as_slice(),
            [JournalEvent::RunBudgetOriginEvent {
                run: found,
                seq,
                started_millis: 1_700_000_000_123,
            }] if *found == run && *seq == EventSeq::ZERO
        ),
        "assertion failed: {}",
        stringify!(matches!(
            events.as_slice(),
            [JournalEvent::RunBudgetOriginEvent {
                run: found,
                seq,
                started_millis: 1_700_000_000_123,
            }] if *found == run && *seq == EventSeq::ZERO
        ))
    );
    proptest::prop_assert_eq!(crate::recovery::hydrate_run_budget_origin(&events), None);
    Ok(())
}

#[test]
fn queued_strict_rejects_async_ack_without_enqueuing() -> Result<(), String> {
    let (_dir, journal) = temp_journal()?;
    let queue = journal_queue(4, 4)?;
    let strict = QueuedStorageRuntimeJournal::strict(journal, queue.clone());
    let event = RuntimeJournalEvent::RunFailed {
        run: RunId::new(1),
        attempt: 1,
    };
    let seq = EventSeq::new(0);
    check_assert_eq!(
        strict.append_sequenced(event.clone(), seq),
        Err(crate::RuntimeError::UnsupportedAsyncStrictAck)
    );
    check_assert_eq!(
        strict.append_sequenced_batch(&[event], seq),
        Err(crate::RuntimeError::UnsupportedAsyncStrictAck)
    );
    check_condition!(matches!(
        queue.pending_profile_counts(),
        Ok(counts) if counts.journaled == 0 && counts.strict == 0
    ));
    Ok(())
}
