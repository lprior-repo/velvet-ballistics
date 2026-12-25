#[test]
fn queued_storage_runtime_journal_drain_all_flushes_past_batch_size()
-> proptest::test_runner::TestCaseResult {
    let (_dir, journal) = temp_journal().map_err(proptest::test_runner::TestCaseError::fail)?;
    let queue = journal_queue(8, 2).map_err(proptest::test_runner::TestCaseError::fail)?;
    let adapter = QueuedStorageRuntimeJournal::journaled(journal.clone(), queue.clone());
    let run = RunId::new(48);
    let workflow = WorkflowDigest::from_bytes([11; 32]);

    proptest::prop_assert_eq!(
        adapter.append_sequenced(
            RuntimeJournalEvent::RunSubmitted { run, workflow },
            EventSeq::new(0),
        ),
        Ok(())
    );
    proptest::prop_assert_eq!(
        adapter.append_sequenced(
            RuntimeJournalEvent::RunCancelled {
                run,
                reason: None,
                attempt: 1
            },
            EventSeq::new(1),
        ),
        Ok(())
    );
    proptest::prop_assert_eq!(
        adapter.append_sequenced(
            RuntimeJournalEvent::RunFailed { run, attempt: 1 },
            EventSeq::new(2),
        ),
        Ok(())
    );
    proptest::prop_assert!(matches!(
        queue.pending_profile_counts(),
        Ok(counts) if counts.journaled == 3 && counts.strict == 0
    ));

    proptest::prop_assert!(matches!(
        adapter.drain_all(),
        Ok(report) if report.drained == 3 && report.written == 3
    ));
    proptest::prop_assert!(matches!(
        queue.pending_profile_counts(),
        Ok(counts) if counts.journaled == 0 && counts.strict == 0
    ));
    proptest::prop_assert!(matches!(journal.events_for_run(run), Ok(events) if events.len() == 3));
    Ok(())
}

#[test]
fn queued_storage_runtime_journal_rejects_unsequenced_append()
-> proptest::test_runner::TestCaseResult {
    let (_dir, journal) = temp_journal().map_err(proptest::test_runner::TestCaseError::fail)?;
    let queue = journal_queue(4, 2).map_err(proptest::test_runner::TestCaseError::fail)?;
    let adapter = QueuedStorageRuntimeJournal::journaled(journal.clone(), queue.clone());
    let run = RunId::new(50);

    proptest::prop_assert!(
        matches!(
            adapter.append(RuntimeJournalEvent::RunCancelled {
                run,
                reason: None,
                attempt: 1
            }),
            Err(crate::RuntimeError::UnsupportedOperation {
                operation: "unsequenced_storage_journal_append"
            })
        ),
        "assertion failed: {}",
        stringify!(matches!(
            adapter.append(RuntimeJournalEvent::RunCancelled {
                run,
                reason: None,
                attempt: 1
            }),
            Err(crate::RuntimeError::UnsupportedOperation {
                operation: "unsequenced_storage_journal_append"
            })
        ))
    );
    proptest::prop_assert!(matches!(
        queue.pending_profile_counts(),
        Ok(counts) if counts.journaled == 0 && counts.strict == 0
    ));
    Ok(())
}

#[test]
fn runtime_shutdown_graceful_drains_owned_queued_journal() -> proptest::test_runner::TestCaseResult
{
    let (_dir, journal) = temp_journal().map_err(proptest::test_runner::TestCaseError::fail)?;
    let queue = journal_queue(8, 1).map_err(proptest::test_runner::TestCaseError::fail)?;
    let runtime_journal = Arc::new(QueuedStorageRuntimeJournal::journaled(
        journal.clone(),
        queue.clone(),
    ));
    let run = RunId::new(49);
    let shard_count = NonZeroUsize::new(1)
        .ok_or_else(|| "invalid shard count".to_owned())
        .map_err(proptest::test_runner::TestCaseError::fail)?;
    let compiled = single_finish_workflow(WorkflowDigest::from_bytes([0; 32]))
        .map_err(proptest::test_runner::TestCaseError::fail)?;
    let mut canonical_parts = compiled.to_parts();
    canonical_parts.digest = WorkflowDigest::from_bytes([0; 32]);
    let canonical = postcard::to_allocvec(&canonical_parts)?;
    canonical_parts.digest = WorkflowDigest::from_bytes(*blake3::hash(&canonical).as_bytes());
    let compiled = CompiledWorkflow::try_from_parts(canonical_parts)?;
    vb_storage::submit_artifact_with_contracts(
        &journal,
        &compiled,
        vb_core::policy::RuntimePolicy::Journaled,
        &[],
    )?;
    let config = ShardConfig {
        policy: vb_core::policy::RuntimePolicy::Journaled,
        ..ShardConfig::default()
    };
    let runtime = Runtime::new(shard_count, config, runtime_journal)?;

    proptest::prop_assert_eq!(
        runtime.submit_direct_with_inputs_grants_and_contracts(
            run,
            compiled,
            Box::from([(SlotIdx::ZERO, vb_core::SlotValue::I64(7))]),
            vb_core::capability::CapabilitySet::empty(),
            Box::from([])
        ),
        Ok(())
    );
    proptest::prop_assert!(matches!(
        queue.pending_profile_counts(),
        Ok(counts) if counts.journaled == 0 && counts.strict == 0
    ));

    let mut runtime = runtime;
    let durable_before_tick = journal.events_for_run(run)?.len();
    proptest::prop_assert_eq!(runtime.tick_all(), Ok(true));
    proptest::prop_assert!(matches!(
        queue.pending_profile_counts(),
        Ok(c) if c.journaled >= 2 && c.strict == 0
    ));
    let pending_before_shutdown = queue.pending_profile_counts()?.journaled;
    proptest::prop_assert_eq!(runtime.shutdown_graceful().map(|_report| ()), Ok(()));
    proptest::prop_assert!(matches!(
        queue.pending_profile_counts(),
        Ok(counts) if counts.journaled == 0 && counts.strict == 0
    ));
    // An 8-slot queue admits one six-row drive unit per tick, so the first tick journals only
    // what it queued; shutdown drains exactly that and no more.
    proptest::prop_assert_eq!(
        journal.events_for_run(run)?.len(),
        durable_before_tick + pending_before_shutdown
    );
    let events = journal.events_for_run(run)?;
    // One unit ran before shutdown, so the run is still live and its finish is not journaled.
    proptest::prop_assert!(
        !events.iter().any(|event| matches!(
            event,
            JournalEvent::RunFinished { run: finished_run, .. } if *finished_run == run
        )),
        "a single unit must not journal the run finish"
    );
    Ok(())
}

#[test]
fn queued_storage_runtime_journal_maps_queue_full_to_runtime_error()
-> proptest::test_runner::TestCaseResult {
    let (_dir, journal) = temp_journal().map_err(proptest::test_runner::TestCaseError::fail)?;
    let queue = journal_queue(1, 1).map_err(proptest::test_runner::TestCaseError::fail)?;
    let adapter = QueuedStorageRuntimeJournal::journaled(journal.clone(), queue);
    let run = RunId::new(46);

    proptest::prop_assert_eq!(
        adapter.append_sequenced(
            RuntimeJournalEvent::RunCancelled {
                run,
                reason: None,
                attempt: 1
            },
            EventSeq::new(0),
        ),
        Ok(())
    );
    proptest::prop_assert!(
        matches!(
            adapter.append_sequenced(
                RuntimeJournalEvent::RunFailed { run, attempt: 1},
                EventSeq::new(1),
            ),
            Err(crate::RuntimeError::StorageJournalAppend { source })
                if matches!(source.as_ref(), vb_storage::JournalError::QueueFull)
        ),
        "assertion failed: {}",
        stringify!(matches!(
            adapter.append_sequenced(
                RuntimeJournalEvent::RunFailed { run, attempt: 1},
                EventSeq::new(1),
            ),
            Err(crate::RuntimeError::StorageJournalAppend { source })
                if matches!(source.as_ref(), vb_storage::JournalError::QueueFull)
        ))
    );
    proptest::prop_assert!(
        matches!(adapter.flush_batch(), Ok(report) if report.drained == 1 && report.written == 1)
    );
    proptest::prop_assert_eq!(
        adapter.append_sequenced(
            RuntimeJournalEvent::RunFailed { run, attempt: 1 },
            EventSeq::new(1),
        ),
        Ok(())
    );
    proptest::prop_assert!(
        matches!(adapter.flush_batch(), Ok(report) if report.drained == 1 && report.written == 1)
    );

    let events = journal.events_for_run(run)?;
    proptest::prop_assert_eq!(
        events,
        vec![
            JournalEvent::RunCancelled {
                run,
                seq: EventSeq::new(0),
                attempt: 1,
                reason: None,
            },
            JournalEvent::RunFailedEvent {
                run,
                seq: EventSeq::new(1),
                attempt: 1,
            },
        ]
    );
    Ok(())
}

#[test]
fn queued_batch_append_waits_behind_pending_predecessor() -> proptest::test_runner::TestCaseResult {
    let (_dir, journal) = temp_journal().map_err(proptest::test_runner::TestCaseError::fail)?;
    let queue = journal_queue(8, 2).map_err(proptest::test_runner::TestCaseError::fail)?;
    let adapter = QueuedStorageRuntimeJournal::journaled(journal.clone(), queue.clone());
    let run = RunId::new(2_010);
    let step = StepIdx::new(4);
    let slot = SlotIdx::new(5);
    let value = vec![1, 2, 3];

    proptest::prop_assert_eq!(
        adapter.append_sequenced(
            RuntimeJournalEvent::StepStarted {
                run,
                step,
                attempt: 1
            },
            EventSeq::new(0),
        ),
        Ok(())
    );
    let batch = [
        RuntimeJournalEvent::SlotWritten {
            run,
            slot,
            value: value.clone(),
            taint: Taint::Clean,
            extra: None,
        },
        RuntimeJournalEvent::AskAnswered { run, step, slot },
        RuntimeJournalEvent::StepSucceeded {
            run,
            step,
            output: slot,
            attempt: 1,
        },
    ];
    proptest::prop_assert_eq!(
        adapter.append_sequenced_batch(&batch, EventSeq::new(1)),
        Ok(())
    );

    proptest::prop_assert_eq!(journal.events_for_run(run)?.len(), 0);
    proptest::prop_assert!(matches!(
        queue.pending_profile_counts(),
        Ok(counts) if counts.journaled == 4 && counts.strict == 0
    ));
    proptest::prop_assert!(matches!(
        adapter.flush_batch(),
        Ok(report) if report.drained == 1 && report.written == 1
    ));
    proptest::prop_assert_eq!(
        journal.events_for_run(run)?,
        vec![JournalEvent::StepStarted {
            run,
            seq: EventSeq::new(0),
            step,
            attempt: 1,
        }]
    );
    proptest::prop_assert!(matches!(
        adapter.flush_batch(),
        Ok(report) if report.drained == 3 && report.written == 3
    ));
    let expected_extra = vb_storage::encode_slot_written_extra(Taint::Clean, None)
        .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
    proptest::prop_assert_eq!(
        journal.events_for_run(run)?,
        vec![
            JournalEvent::StepStarted {
                run,
                seq: EventSeq::new(0),
                step,
                attempt: 1,
            },
            JournalEvent::SlotWrittenEvent {
                run,
                seq: EventSeq::new(1),
                slot,
                value: Some(value),
                extra: Some(expected_extra),
                attempt: 1,
            },
            JournalEvent::AskAnsweredEvent {
                run,
                seq: EventSeq::new(2),
                step,
                attempt: 1,
            },
            JournalEvent::StepSucceeded {
                run,
                seq: EventSeq::new(3),
                step,
                output: slot,
            },
        ]
    );
    Ok(())
}

#[test]
fn queued_batch_append_returns_typed_error_when_batch_would_overfill_queue()
-> proptest::test_runner::TestCaseResult {
    let (_dir, journal) = temp_journal().map_err(proptest::test_runner::TestCaseError::fail)?;
    let queue = journal_queue(2, 2).map_err(proptest::test_runner::TestCaseError::fail)?;
    let adapter = QueuedStorageRuntimeJournal::journaled(journal.clone(), queue.clone());
    let run = RunId::new(2_011);
    let step = StepIdx::new(6);
    let slot = SlotIdx::new(7);

    proptest::prop_assert_eq!(
        adapter.append_sequenced(
            RuntimeJournalEvent::StepStarted {
                run,
                step,
                attempt: 1
            },
            EventSeq::new(0),
        ),
        Ok(())
    );
    let batch = [
        RuntimeJournalEvent::AskAnswered { run, step, slot },
        RuntimeJournalEvent::StepSucceeded {
            run,
            step,
            output: slot,
            attempt: 1,
        },
    ];
    proptest::prop_assert!(
        matches!(
            adapter.append_sequenced_batch(&batch, EventSeq::new(1)),
            Err(crate::RuntimeError::StorageJournalAppend { source })
                if matches!(source.as_ref(), vb_storage::JournalError::QueueFull)
        ),
        "assertion failed: {}",
        stringify!(matches!(
            adapter.append_sequenced_batch(&batch, EventSeq::new(1)),
            Err(crate::RuntimeError::StorageJournalAppend { source })
                if matches!(source.as_ref(), vb_storage::JournalError::QueueFull)
        ))
    );

    proptest::prop_assert_eq!(journal.events_for_run(run)?.len(), 0);
    proptest::prop_assert!(matches!(
        queue.pending_profile_counts(),
        Ok(counts) if counts.journaled == 1 && counts.strict == 0
    ));
    proptest::prop_assert!(matches!(
        adapter.flush_batch(),
        Ok(report) if report.drained == 1 && report.written == 1
    ));
    proptest::prop_assert_eq!(
        journal.events_for_run(run)?,
        vec![JournalEvent::StepStarted {
            run,
            seq: EventSeq::new(0),
            step,
            attempt: 1,
        }]
    );
    Ok(())
}

#[test]
fn storage_runtime_journal_probe_delegates_to_fjall_health() -> proptest::test_runner::TestCaseResult
{
    let (_dir, journal) = temp_journal().map_err(proptest::test_runner::TestCaseError::fail)?;
    let adapter = StorageRuntimeJournal::journaled(journal);

    proptest::prop_assert_eq!(adapter.probe(), Ok(()));
    Ok(())
}

#[test]
fn queued_storage_runtime_journal_probe_rejects_full_queue() -> proptest::test_runner::TestCaseResult
{
    let (_dir, journal) = temp_journal().map_err(proptest::test_runner::TestCaseError::fail)?;
    let queue = journal_queue(1, 1).map_err(proptest::test_runner::TestCaseError::fail)?;
    let adapter = QueuedStorageRuntimeJournal::journaled(journal, queue);
    let run = RunId::new(47);

    proptest::prop_assert_eq!(
        adapter.append_sequenced(
            RuntimeJournalEvent::RunCancelled {
                run,
                reason: None,
                attempt: 1
            },
            EventSeq::new(0),
        ),
        Ok(())
    );

    proptest::prop_assert!(
        matches!(
            adapter.probe(),
            Err(crate::RuntimeError::StorageJournalAppend { source })
                if matches!(source.as_ref(), vb_storage::JournalError::QueueFull)
        ),
        "assertion failed: {}",
        stringify!(matches!(
            adapter.probe(),
            Err(crate::RuntimeError::StorageJournalAppend { source })
                if matches!(source.as_ref(), vb_storage::JournalError::QueueFull)
        ))
    );
    Ok(())
}

#[test]
fn volatile_runtime_journal_accepts_appends_until_configured_capacity()
-> proptest::test_runner::TestCaseResult {
    let capacity = NonZeroUsize::new(2)
        .ok_or_else(|| "invalid journal capacity".to_owned())
        .map_err(proptest::test_runner::TestCaseError::fail)?;
    let journal = VolatileRuntimeJournal::with_capacity(capacity);
    let run = RunId::new(51);
    let workflow = WorkflowDigest::from_bytes([13; 32]);
    let first = RuntimeJournalEvent::RunSubmitted { run, workflow };
    let second = RuntimeJournalEvent::RunFinished {
        run,
        result: SlotIdx::new(0),
        attempt: 1,
    };

    proptest::prop_assert_eq!(journal.append(first.clone()), Ok(()));
    proptest::prop_assert_eq!(journal.append(second.clone()), Ok(()));

    proptest::prop_assert_eq!(journal.snapshot(), Ok(vec![first, second]));
    Ok(())
}

#[test]
fn volatile_runtime_journal_returns_journal_full_and_preserves_entries_when_capacity_is_reached()
-> proptest::test_runner::TestCaseResult {
    let capacity = NonZeroUsize::new(1)
        .ok_or_else(|| "invalid journal capacity".to_owned())
        .map_err(proptest::test_runner::TestCaseError::fail)?;
    let journal = VolatileRuntimeJournal::with_capacity(capacity);
    let run = RunId::new(52);
    let workflow = WorkflowDigest::from_bytes([14; 32]);
    let kept = RuntimeJournalEvent::RunSubmitted { run, workflow };
    let rejected = RuntimeJournalEvent::RunFailed { run, attempt: 1 };

    proptest::prop_assert_eq!(journal.append(kept.clone()), Ok(()));
    proptest::prop_assert_eq!(
        journal.append(rejected),
        Err(crate::RuntimeError::JournalFull { capacity: 1 })
    );

    proptest::prop_assert_eq!(journal.snapshot(), Ok(vec![kept]));
    Ok(())
}

#[test]
fn volatile_runtime_journal_snapshots_remain_stable_after_full_append_rejection()
-> proptest::test_runner::TestCaseResult {
    let capacity = NonZeroUsize::new(2)
        .ok_or_else(|| "invalid journal capacity".to_owned())
        .map_err(proptest::test_runner::TestCaseError::fail)?;
    let journal = VolatileRuntimeJournal::with_capacity(capacity);
    let run = RunId::new(53);
    let first = RuntimeJournalEvent::RunCancelled {
        run,
        reason: None,
        attempt: 1,
    };
    let second = RuntimeJournalEvent::RunFailed { run, attempt: 1 };
    let rejected = RuntimeJournalEvent::WaitScheduled {
        run,
        step: StepIdx::new(1),
    };

    proptest::prop_assert_eq!(journal.append(first.clone()), Ok(()));
    proptest::prop_assert_eq!(journal.append(second.clone()), Ok(()));
    proptest::prop_assert_eq!(
        journal.append(rejected),
        Err(crate::RuntimeError::JournalFull { capacity: 2 })
    );

    let expected = Ok(vec![first, second]);
    proptest::prop_assert_eq!(journal.snapshot(), expected.clone());
    proptest::prop_assert_eq!(journal.snapshot(), expected);
    Ok(())
}

#[test]
fn shutdown_forces_syncall_for_journaled_events() -> proptest::test_runner::TestCaseResult {
    let (dir, journal) = temp_journal().map_err(proptest::test_runner::TestCaseError::fail)?;
    let journal_path = dir.path().to_path_buf();
    let queue = journal_queue(8, 4).map_err(proptest::test_runner::TestCaseError::fail)?;
    let adapter = QueuedStorageRuntimeJournal::journaled(journal.clone(), queue.clone());
    let run = RunId::new(2_001);

    for i in 0u16..5u16 {
        proptest::prop_assert_eq!(
            adapter.append_sequenced(
                RuntimeJournalEvent::StepStarted {
                    run,
                    step: StepIdx::new(i),
                    attempt: 1
                },
                EventSeq::new(u64::from(i)),
            ),
            Ok(())
        );
    }

    proptest::prop_assert!(matches!(
        queue.pending_profile_counts(),
        Ok(counts) if counts.journaled == 5 && counts.strict == 0
    ));

    let report = adapter
        .drain_for_shutdown()
        .map_err(|error| error.to_string())
        .map_err(proptest::test_runner::TestCaseError::fail)?;
    proptest::prop_assert_eq!(report.drained, 5);
    proptest::prop_assert_eq!(report.written, 5);
    proptest::prop_assert!(matches!(
        queue.pending_profile_counts(),
        Ok(counts) if counts.journaled == 0 && counts.strict == 0
    ));

    drop(adapter);
    drop(queue);
    drop(journal);

    let reopened = FjallJournal::open(&journal_path, None)
        .map_err(|error| error.to_string())
        .map(Arc::new)
        .map_err(proptest::test_runner::TestCaseError::fail)?;
    let events = reopened
        .events_for_run(run)
        .map_err(|error| error.to_string())
        .map_err(proptest::test_runner::TestCaseError::fail)?;
    proptest::prop_assert_eq!(
        events.len(),
        5,
        "all 5 enqueued journaled events must survive the simulated restart after drain_for_shutdown"
    );
    for (i, event) in events.iter().enumerate() {
        let i_u16 = u16::try_from(i)?;
        let i_u64 = u64::try_from(i)?;
        proptest::prop_assert!(
            matches!(
                event,
                JournalEvent::StepStarted { run: r, seq, step, .. }
                    if *r == run && *seq == EventSeq::new(i_u64) && *step == StepIdx::new(i_u16)
            ),
            "event {i} must replay with the exact run/seq/step that was enqueued; got {event:?}"
        );
    }
    Ok(())
}

#[test]
fn drain_for_shutdown_empties_pending_writes_and_makes_them_durable()
-> proptest::test_runner::TestCaseResult {
    let (dir, journal) = temp_journal().map_err(proptest::test_runner::TestCaseError::fail)?;
    let journal_path = dir.path().to_path_buf();
    let queue = journal_queue(8, 2).map_err(proptest::test_runner::TestCaseError::fail)?;
    let adapter = QueuedStorageRuntimeJournal::journaled(journal.clone(), queue.clone());
    let run = RunId::new(2_002);

    for i in 0u16..4u16 {
        proptest::prop_assert_eq!(
            adapter.append_sequenced(
                RuntimeJournalEvent::StepStarted {
                    run,
                    step: StepIdx::new(i),
                    attempt: 1
                },
                EventSeq::new(u64::from(i)),
            ),
            Ok(())
        );
    }
    proptest::prop_assert!(matches!(
        queue.pending_profile_counts(),
        Ok(counts) if counts.journaled == 4 && counts.strict == 0
    ));

    let report = adapter
        .drain_for_shutdown()
        .map_err(|error| error.to_string())
        .map_err(proptest::test_runner::TestCaseError::fail)?;
    proptest::prop_assert_eq!(report.drained, 4);
    proptest::prop_assert_eq!(report.written, 4);

    proptest::prop_assert!(matches!(
        queue.pending_profile_counts(),
        Ok(counts) if counts.journaled == 0 && counts.strict == 0
    ));

    drop(adapter);
    drop(queue);
    drop(journal);
    let reopened = FjallJournal::open(&journal_path, None)
        .map_err(|error| error.to_string())
        .map(Arc::new)
        .map_err(proptest::test_runner::TestCaseError::fail)?;
    let events = reopened
        .events_for_run(run)
        .map_err(|error| error.to_string())
        .map_err(proptest::test_runner::TestCaseError::fail)?;
    proptest::prop_assert_eq!(events.len(), 4);
    Ok(())
}

#[test]
fn charged_batch_bytes_does_not_spurious_overflow_on_final_u64_max_event()
-> proptest::test_runner::TestCaseResult {
    let journal = VolatileRuntimeJournal::new();
    let event = RuntimeJournalEvent::RunFailed {
        run: RunId::new(2_010),
        attempt: 1,
    };

    let single = crate::journal::charged_batch_bytes(
        &journal,
        std::slice::from_ref(&event),
        EventSeq::new(u64::MAX - 1),
    )?;
    proptest::prop_assert!(single > 0);

    let pair = [event.clone(), event];
    let overflow =
        crate::journal::charged_batch_bytes(&journal, &pair, EventSeq::new(u64::MAX - 1));
    proptest::prop_assert!(
        matches!(
            overflow,
            Err(crate::RuntimeError::StorageJournalAppend { source })
                if matches!(source.as_ref(), vb_storage::JournalError::SequenceOverflow)
        ),
        "assertion failed: {}",
        stringify!(matches!(
            overflow,
            Err(crate::RuntimeError::StorageJournalAppend { source })
                if matches!(source.as_ref(), vb_storage::JournalError::SequenceOverflow)
        ))
    );
    Ok(())
}

#[test]
fn storage_runtime_journal_journaled_drain_for_shutdown_persists_events()
-> proptest::test_runner::TestCaseResult {
    let (dir, journal) = temp_journal().map_err(proptest::test_runner::TestCaseError::fail)?;
    let journal_path = dir.path().to_path_buf();
    let adapter = StorageRuntimeJournal::journaled(journal.clone());
    let run = RunId::new(2_011);

    adapter.append_sequenced(
        RuntimeJournalEvent::StepStarted {
            run,
            step: StepIdx::new(0),
            attempt: 1,
        },
        EventSeq::new(0),
    )?;

    let report = adapter.drain_for_shutdown()?;
    proptest::prop_assert_eq!(report.drained, 0);
    proptest::prop_assert_eq!(report.written, 0);

    drop(adapter);
    drop(journal);

    let reopened = FjallJournal::open(&journal_path, None)?;
    let events = reopened.events_for_run(run)?;
    proptest::prop_assert_eq!(events.len(), 1);
    Ok(())
}

#[test]
fn storage_runtime_journal_strict_batch_commits_atomically_and_rejects_duplicate()
-> proptest::test_runner::TestCaseResult {
    let (_dir, journal) = temp_journal().map_err(proptest::test_runner::TestCaseError::fail)?;
    let adapter = StorageRuntimeJournal::strict(journal.clone());
    let run = RunId::new(2_012);
    let batch = [
        RuntimeJournalEvent::StepStarted {
            run,
            step: StepIdx::new(0),
            attempt: 1,
        },
        RuntimeJournalEvent::StepFailed {
            run,
            step: StepIdx::new(0),
            attempt: 1,
        },
    ];

    adapter.append_sequenced_batch(&batch, EventSeq::new(0))?;

    let dup = adapter.append_sequenced_batch(&batch, EventSeq::new(0));
    proptest::prop_assert!(
        matches!(
            dup,
            Err(crate::RuntimeError::StorageJournalAppend { source })
                if matches!(source.as_ref(), vb_storage::JournalError::DuplicateEvent { .. })
        ),
        "assertion failed: {}",
        stringify!(matches!(
            dup,
            Err(crate::RuntimeError::StorageJournalAppend { source })
                if matches!(source.as_ref(), vb_storage::JournalError::DuplicateEvent { .. })
        ))
    );

    let events = journal.events_for_run(run)?;
    proptest::prop_assert_eq!(events.len(), 2);
    Ok(())
}
