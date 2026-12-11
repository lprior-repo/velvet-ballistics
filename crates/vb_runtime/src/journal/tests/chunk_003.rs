#[test]
fn queued_storage_runtime_journal_drain_all_flushes_past_batch_size() -> Result<(), String> {
    let (_dir, journal) = temp_journal()?;
    let queue = journal_queue(8, 2)?;
    let adapter = QueuedStorageRuntimeJournal::journaled(journal.clone(), queue.clone());
    let run = RunId::new(48);
    let workflow = WorkflowDigest::from_bytes([11; 32]);

    assert_eq!(
        adapter.append_sequenced(
            RuntimeJournalEvent::RunSubmitted { run, workflow },
            EventSeq::new(0),
        ),
        Ok(())
    );
    assert_eq!(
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
    assert_eq!(
        adapter.append_sequenced(
            RuntimeJournalEvent::RunFailed { run, attempt: 1 },
            EventSeq::new(2),
        ),
        Ok(())
    );
    assert!(matches!(
        queue.pending_profile_counts(),
        Ok(counts) if counts.journaled == 3 && counts.strict == 0
    ));

    assert!(matches!(
        adapter.drain_all(),
        Ok(report) if report.drained == 3 && report.written == 3
    ));
    assert!(matches!(
        queue.pending_profile_counts(),
        Ok(counts) if counts.journaled == 0 && counts.strict == 0
    ));
    assert!(matches!(journal.events_for_run(run), Ok(events) if events.len() == 3));
    Ok(())
}

#[test]
fn queued_storage_runtime_journal_rejects_unsequenced_append() -> Result<(), String> {
    let (_dir, journal) = temp_journal()?;
    let queue = journal_queue(4, 2)?;
    let adapter = QueuedStorageRuntimeJournal::journaled(journal.clone(), queue.clone());
    let run = RunId::new(50);

    assert!(matches!(
        adapter.append(RuntimeJournalEvent::RunCancelled {
            run,
            reason: None,
            attempt: 1
        }),
        Err(crate::RuntimeError::UnsupportedOperation {
            operation: "unsequenced_storage_journal_append"
        })
    ));
    assert!(matches!(
        queue.pending_profile_counts(),
        Ok(counts) if counts.journaled == 0 && counts.strict == 0
    ));
    Ok(())
}

#[test]
fn runtime_shutdown_graceful_drains_owned_queued_journal() -> Result<(), String> {
    let (_dir, journal) = temp_journal()?;
    let queue = journal_queue(8, 1)?;
    let runtime_journal = Arc::new(QueuedStorageRuntimeJournal::journaled(
        journal.clone(),
        queue.clone(),
    ));
    let run = RunId::new(49);
    let shard_count = NonZeroUsize::new(1).ok_or_else(|| "invalid shard count".to_owned())?;
    let compiled = single_finish_workflow(WorkflowDigest::from_bytes([0; 32]))?;
    let mut canonical_parts = compiled.to_parts();
    canonical_parts.digest = WorkflowDigest::from_bytes([0; 32]);
    let canonical = postcard::to_allocvec(&canonical_parts).map_err(|error| error.to_string())?;
    canonical_parts.digest = WorkflowDigest::from_bytes(*blake3::hash(&canonical).as_bytes());
    let compiled =
        CompiledWorkflow::try_from_parts(canonical_parts).map_err(|error| error.to_string())?;
    vb_storage::submit_artifact_with_contracts(
        &journal,
        &compiled,
        vb_core::policy::RuntimePolicy::Journaled,
        &[],
    )
    .map_err(|error| error.to_string())?;
    let mut config = ShardConfig::default();
    config.policy = vb_core::policy::RuntimePolicy::Journaled;
    let runtime = Runtime::new(shard_count, config, runtime_journal).expect("valid test configuration");

    assert_eq!(
        runtime.submit_direct_with_inputs_grants_and_contracts(
            run,
            compiled,
            Box::from([(SlotIdx::ZERO, vb_core::SlotValue::I64(7))]),
            vb_core::capability::CapabilitySet::empty(),
            Box::from([])
        ),
        Ok(())
    );
    assert!(matches!(
        queue.pending_profile_counts(),
        Ok(counts) if counts.journaled == 0 && counts.strict == 0
    ));

    let mut runtime = runtime;
    assert_eq!(runtime.tick_all(), Ok(true));
    // The run header is already drained before acknowledgement; shutdown drains
    // the post-admission execution evidence from the initialized-result Finish step.
    assert!(matches!(
        queue.pending_profile_counts(),
        Ok(c) if c.journaled >= 2 && c.strict == 0
    ));
    assert_eq!(runtime.shutdown_graceful().map(|_report| ()), Ok(()));
    assert!(matches!(
        queue.pending_profile_counts(),
        Ok(counts) if counts.journaled == 0 && counts.strict == 0
    ));
    // RunSubmitted, RunAdmission, step evidence and terminal evidence are durable.
    assert!(matches!(journal.events_for_run(run), Ok(events) if events.len() >= 5));
    let events = journal
        .events_for_run(run)
        .map_err(|error| error.to_string())?;
    assert!(events.iter().any(|event| matches!(event, JournalEvent::RunFinished { run: finished_run, result: SlotIdx::ZERO, attempt: 1, .. } if *finished_run == run)));
    Ok(())
}

#[test]
fn queued_storage_runtime_journal_maps_queue_full_to_runtime_error() -> Result<(), String> {
    let (_dir, journal) = temp_journal()?;
    let queue = journal_queue(1, 1)?;
    let adapter = QueuedStorageRuntimeJournal::journaled(journal.clone(), queue);
    let run = RunId::new(46);

    assert_eq!(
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
    assert!(matches!(
        adapter.append_sequenced(
            RuntimeJournalEvent::RunFailed { run, attempt: 1},
            EventSeq::new(1),
        ),
        Err(crate::RuntimeError::StorageJournalAppend { source })
            if matches!(source.as_ref(), vb_storage::JournalError::QueueFull)
    ));
    assert!(
        matches!(adapter.flush_batch(), Ok(report) if report.drained == 1 && report.written == 1)
    );
    assert_eq!(
        adapter.append_sequenced(
            RuntimeJournalEvent::RunFailed { run, attempt: 1 },
            EventSeq::new(1),
        ),
        Ok(())
    );
    assert!(
        matches!(adapter.flush_batch(), Ok(report) if report.drained == 1 && report.written == 1)
    );

    let events = journal
        .events_for_run(run)
        .map_err(|error| error.to_string())?;
    assert_eq!(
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
fn queued_batch_append_waits_behind_pending_predecessor() -> Result<(), String> {
    let (_dir, journal) = temp_journal()?;
    let queue = journal_queue(8, 2)?;
    let adapter = QueuedStorageRuntimeJournal::journaled(journal.clone(), queue.clone());
    let run = RunId::new(2_010);
    let step = StepIdx::new(4);
    let slot = SlotIdx::new(5);
    let value = vec![1, 2, 3];

    assert_eq!(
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
    assert_eq!(
        adapter.append_sequenced_batch(&batch, EventSeq::new(1)),
        Ok(())
    );

    assert!(matches!(journal.events_for_run(run), Ok(events) if events.is_empty()));
    assert!(matches!(
        queue.pending_profile_counts(),
        Ok(counts) if counts.journaled == 4 && counts.strict == 0
    ));
    assert!(matches!(
        adapter.flush_batch(),
        Ok(report) if report.drained == 1 && report.written == 1
    ));
    assert_eq!(
        journal
            .events_for_run(run)
            .map_err(|error| error.to_string())?,
        vec![JournalEvent::StepStarted {
            run,
            seq: EventSeq::new(0),
            step,
            attempt: 1,
        }]
    );
    assert!(matches!(
        adapter.flush_batch(),
        Ok(report) if report.drained == 3 && report.written == 3
    ));
    let expected_extra = vb_storage::encode_slot_written_extra(Taint::Clean, None)
        .map_err(|error| format!("{error:?}"))?;
    assert_eq!(
        journal
            .events_for_run(run)
            .map_err(|error| error.to_string())?,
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
fn queued_batch_append_returns_typed_error_when_batch_would_overfill_queue() -> Result<(), String> {
    let (_dir, journal) = temp_journal()?;
    let queue = journal_queue(2, 2)?;
    let adapter = QueuedStorageRuntimeJournal::journaled(journal.clone(), queue.clone());
    let run = RunId::new(2_011);
    let step = StepIdx::new(6);
    let slot = SlotIdx::new(7);

    assert_eq!(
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
    assert!(matches!(
        adapter.append_sequenced_batch(&batch, EventSeq::new(1)),
        Err(crate::RuntimeError::StorageJournalAppend { source })
            if matches!(source.as_ref(), vb_storage::JournalError::QueueFull)
    ));

    assert!(matches!(journal.events_for_run(run), Ok(events) if events.is_empty()));
    assert!(matches!(
        queue.pending_profile_counts(),
        Ok(counts) if counts.journaled == 1 && counts.strict == 0
    ));
    assert!(matches!(
        adapter.flush_batch(),
        Ok(report) if report.drained == 1 && report.written == 1
    ));
    assert_eq!(
        journal
            .events_for_run(run)
            .map_err(|error| error.to_string())?,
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
fn storage_runtime_journal_probe_delegates_to_fjall_health() -> Result<(), String> {
    let (_dir, journal) = temp_journal()?;
    let adapter = StorageRuntimeJournal::journaled(journal);

    assert_eq!(adapter.probe(), Ok(()));
    Ok(())
}

#[test]
fn queued_storage_runtime_journal_probe_rejects_full_queue() -> Result<(), String> {
    let (_dir, journal) = temp_journal()?;
    let queue = journal_queue(1, 1)?;
    let adapter = QueuedStorageRuntimeJournal::journaled(journal, queue);
    let run = RunId::new(47);

    assert_eq!(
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

    assert!(matches!(
        adapter.probe(),
        Err(crate::RuntimeError::StorageJournalAppend { source })
            if matches!(source.as_ref(), vb_storage::JournalError::QueueFull)
    ));
    Ok(())
}

#[test]
fn volatile_runtime_journal_accepts_appends_until_configured_capacity() -> Result<(), String> {
    let capacity = NonZeroUsize::new(2).ok_or_else(|| "invalid journal capacity".to_owned())?;
    let journal = VolatileRuntimeJournal::with_capacity(capacity);
    let run = RunId::new(51);
    let workflow = WorkflowDigest::from_bytes([13; 32]);
    let first = RuntimeJournalEvent::RunSubmitted { run, workflow };
    let second = RuntimeJournalEvent::RunFinished {
        run,
        result: SlotIdx::new(0),
        attempt: 1,
    };

    assert_eq!(journal.append(first.clone()), Ok(()));
    assert_eq!(journal.append(second.clone()), Ok(()));

    assert_eq!(journal.snapshot(), Ok(vec![first, second]));
    Ok(())
}

#[test]
fn volatile_runtime_journal_returns_journal_full_and_preserves_entries_when_capacity_is_reached()
-> Result<(), String> {
    let capacity = NonZeroUsize::new(1).ok_or_else(|| "invalid journal capacity".to_owned())?;
    let journal = VolatileRuntimeJournal::with_capacity(capacity);
    let run = RunId::new(52);
    let workflow = WorkflowDigest::from_bytes([14; 32]);
    let kept = RuntimeJournalEvent::RunSubmitted { run, workflow };
    let rejected = RuntimeJournalEvent::RunFailed { run, attempt: 1 };

    assert_eq!(journal.append(kept.clone()), Ok(()));
    assert_eq!(
        journal.append(rejected),
        Err(crate::RuntimeError::JournalFull { capacity: 1 })
    );

    assert_eq!(journal.snapshot(), Ok(vec![kept]));
    Ok(())
}

#[test]
fn volatile_runtime_journal_snapshots_remain_stable_after_full_append_rejection()
-> Result<(), String> {
    let capacity = NonZeroUsize::new(2).ok_or_else(|| "invalid journal capacity".to_owned())?;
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

    assert_eq!(journal.append(first.clone()), Ok(()));
    assert_eq!(journal.append(second.clone()), Ok(()));
    assert_eq!(
        journal.append(rejected),
        Err(crate::RuntimeError::JournalFull { capacity: 2 })
    );

    let expected = Ok(vec![first, second]);
    assert_eq!(journal.snapshot(), expected.clone());
    assert_eq!(journal.snapshot(), expected);
    Ok(())
}

#[test]
fn shutdown_forces_syncall_for_journaled_events() -> Result<(), String> {
    // Given a QueuedStorageRuntimeJournal over a temporary Fjall directory,
    // enqueue several journaled events but do NOT call `close` or
    // `persist_strict` explicitly. The runtime shutdown boundary must invoke
    // the durability barrier itself, so when the journal is dropped and a
    // fresh FjallJournal is opened on the same path (the simulated restart),
    // every drained event must be replayable. This pins Master §49
    // Crash-Consistency Rule for the journaled profile path.
    let (dir, journal) = temp_journal()?;
    let journal_path = dir.path().to_path_buf();
    let queue = journal_queue(8, 4)?;
    let adapter = QueuedStorageRuntimeJournal::journaled(journal.clone(), queue.clone());
    let run = RunId::new(2_001);

    for i in 0u16..5u16 {
        assert_eq!(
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

    assert!(matches!(
        queue.pending_profile_counts(),
        Ok(counts) if counts.journaled == 5 && counts.strict == 0
    ));

    let report = adapter
        .drain_for_shutdown()
        .map_err(|error| error.to_string())
        .expect("drain_for_shutdown must succeed");
    assert_eq!(report.drained, 5);
    assert_eq!(report.written, 5);
    assert!(matches!(
        queue.pending_profile_counts(),
        Ok(counts) if counts.journaled == 0 && counts.strict == 0
    ));

    // Drop the in-memory journal references (simulating process shutdown) but
    // keep the directory alive on disk for the simulated restart.
    drop(adapter);
    drop(queue);
    drop(journal);

    // Simulated restart: open a brand-new FjallJournal on the same path
    // without invoking `persist_strict` ourselves. If the shutdown boundary
    // did not force a durability barrier, the WAL fsync would be missing and
    // the events could be unrecoverable after a real power-loss. The reopen
    // exercises the durability end-to-end regardless.
    let reopened = FjallJournal::open(&journal_path, None)
        .map_err(|error| error.to_string())
        .map(Arc::new)
        .expect("reopened journal must open on the same path");
    let events = reopened
        .events_for_run(run)
        .map_err(|error| error.to_string())
        .expect("replay on reopened journal must succeed");
    assert_eq!(
        events.len(),
        5,
        "all 5 enqueued journaled events must survive the simulated restart after drain_for_shutdown"
    );
    for (i, event) in events.iter().enumerate() {
        let i_u16 = u16::try_from(i).map_err(|error| error.to_string())?;
        let i_u64 = u64::try_from(i).map_err(|error| error.to_string())?;
        assert!(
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
fn drain_for_shutdown_empties_pending_writes_and_makes_them_durable() -> Result<(), String> {
    // Sibling to the pre-existing `queued_journal_drain_for_shutdown_empties_all_pending_writes`
    // test. The earlier test only asserts queue emptiness; this one adds the
    // durability half of the contract: after the shutdown boundary returns Ok,
    // every drained event must be replayable on a freshly-opened journal.
    // Together the two tests pin the full shutdown contract: queue empty
    // AND events durable.
    let (dir, journal) = temp_journal()?;
    let journal_path = dir.path().to_path_buf();
    let queue = journal_queue(8, 2)?;
    let adapter = QueuedStorageRuntimeJournal::journaled(journal.clone(), queue.clone());
    let run = RunId::new(2_002);

    for i in 0u16..4u16 {
        assert_eq!(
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
    assert!(matches!(
        queue.pending_profile_counts(),
        Ok(counts) if counts.journaled == 4 && counts.strict == 0
    ));

    let report = adapter
        .drain_for_shutdown()
        .map_err(|error| error.to_string())
        .expect("drain_for_shutdown must succeed");
    assert_eq!(report.drained, 4);
    assert_eq!(report.written, 4);

    // Queue is empty (the original contract).
    assert!(matches!(
        queue.pending_profile_counts(),
        Ok(counts) if counts.journaled == 0 && counts.strict == 0
    ));

    // And the drained events are durable on disk: a fresh journal opened on
    // the same path sees them.
    drop(adapter);
    drop(queue);
    drop(journal);
    let reopened = FjallJournal::open(&journal_path, None)
        .map_err(|error| error.to_string())
        .map(Arc::new)
        .expect("reopened journal must open on the same path");
    let events = reopened
        .events_for_run(run)
        .map_err(|error| error.to_string())
        .expect("replay on reopened journal must succeed");
    assert_eq!(events.len(), 4);
    Ok(())
}

#[test]
fn charged_batch_bytes_does_not_spurious_overflow_on_final_u64_max_event() -> Result<(), String> {
    let journal = VolatileRuntimeJournal::new();
    let event = RuntimeJournalEvent::RunFailed {
        run: RunId::new(2_010),
        attempt: 1,
    };

    let single = crate::journal::charged_batch_bytes(&journal, std::slice::from_ref(&event), EventSeq::new(u64::MAX - 1))
        .map_err(|error| error.to_string())?;
    assert!(single > 0);

    let pair = [event.clone(), event];
    let overflow = crate::journal::charged_batch_bytes(&journal, &pair, EventSeq::new(u64::MAX - 1));
    assert!(matches!(
        overflow,
        Err(crate::RuntimeError::StorageJournalAppend { source })
            if matches!(source.as_ref(), vb_storage::JournalError::SequenceOverflow)
    ));
    Ok(())
}

#[test]
fn storage_runtime_journal_journaled_drain_for_shutdown_persists_events() -> Result<(), String> {
    let (dir, journal) = temp_journal()?;
    let journal_path = dir.path().to_path_buf();
    let adapter = StorageRuntimeJournal::journaled(journal.clone());
    let run = RunId::new(2_011);

    adapter
        .append_sequenced(
            RuntimeJournalEvent::StepStarted {
                run,
                step: StepIdx::new(0),
                attempt: 1,
            },
            EventSeq::new(0),
        )
        .map_err(|error| error.to_string())?;

    let report = adapter
        .drain_for_shutdown()
        .map_err(|error| error.to_string())?;
    assert_eq!(report.drained, 0);
    assert_eq!(report.written, 0);

    drop(adapter);
    drop(journal);

    let reopened = FjallJournal::open(&journal_path, None).map_err(|error| error.to_string())?;
    let events = reopened
        .events_for_run(run)
        .map_err(|error| error.to_string())?;
    assert_eq!(events.len(), 1);
    Ok(())
}

#[test]
fn storage_runtime_journal_strict_batch_commits_atomically_and_rejects_duplicate()
-> Result<(), String> {
    let (_dir, journal) = temp_journal()?;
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

    adapter
        .append_sequenced_batch(&batch, EventSeq::new(0))
        .map_err(|error| error.to_string())?;

    let dup = adapter.append_sequenced_batch(&batch, EventSeq::new(0));
    assert!(matches!(
        dup,
        Err(crate::RuntimeError::StorageJournalAppend { source })
            if matches!(source.as_ref(), vb_storage::JournalError::DuplicateEvent { .. })
    ));

    let events = journal
        .events_for_run(run)
        .map_err(|error| error.to_string())?;
    assert_eq!(events.len(), 2);
    Ok(())
}
