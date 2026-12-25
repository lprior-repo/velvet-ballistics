fn queued_journal_fixture(
    prefix: &str,
    capacity: usize,
    batch_size: usize,
) -> Result<
    (
        std::sync::Arc<vb_storage::FjallJournal>,
        std::sync::Arc<vb_storage::JournalWriterQueue>,
        std::sync::Arc<crate::journal::QueuedStorageRuntimeJournal>,
        SharedRuntimeJournal,
    ),
    String,
> {
    let base = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target");
    std::fs::create_dir_all(&base).map_err(|error| error.to_string())?;
    let dir = tempfile::Builder::new()
        .prefix(prefix)
        .tempdir_in(base)
        .map_err(|error| error.to_string())?;
    let journal = std::sync::Arc::new(
        vb_storage::FjallJournal::open(dir.keep(), None).map_err(|error| error.to_string())?,
    );
    let queue = std::sync::Arc::new(
        vb_storage::JournalWriterQueue::new(
            capacity,
            batch_size,
            vb_storage::StorageLimits::DEFAULT,
        )
        .map_err(|error| error.to_string())?,
    );
    let adapter = std::sync::Arc::new(crate::journal::QueuedStorageRuntimeJournal::journaled(
        journal.clone(),
        queue.clone(),
    ));
    let shared: SharedRuntimeJournal = adapter.clone();
    Ok((journal, queue, adapter, shared))
}

fn fill_queue_to_one_free_slot(
    queue: &vb_storage::JournalWriterQueue,
    capacity: usize,
    first_filler_run: u64,
) -> Result<usize, String> {
    let target_pending = capacity
        .checked_sub(1)
        .ok_or("queue capacity must leave one slot")?;
    let counts_before_fill = queue
        .pending_profile_counts()
        .map_err(|error| error.to_string())?;
    if counts_before_fill.journaled > target_pending {
        return Err(format!(
            "submit queued {} journaled rows, exceeding target {target_pending}",
            counts_before_fill.journaled
        ));
    }
    let filler_needed = target_pending.saturating_sub(counts_before_fill.journaled);
    for offset in 0..filler_needed {
        let offset = u64::try_from(offset).map_err(|error| error.to_string())?;
        let run_number = first_filler_run
            .checked_add(offset)
            .ok_or("filler run id overflow")?;
        queue
            .enqueue_journaled(vb_storage::JournalEvent::RunCancelled {
                run: RunId::new(run_number),
                seq: vb_storage::EventSeq::ZERO,
                attempt: 1,
                reason: None,
            })
            .map_err(|error| error.to_string())?;
    }
    queue
        .pending_profile_counts()
        .map(|counts| counts.journaled)
        .map_err(|error| error.to_string())
}

/// Ticks and drains the queue until the run waits on its action. A queue admits one drive
/// unit per tick and a unit can emit six rows, so small queues reach the action over
/// several ticks instead of one.
fn drive_to_pending_action(
    shard: &mut Shard,
    queue: &vb_storage::JournalWriterQueue,
    journal: &vb_storage::FjallJournal,
    run: RunId,
) -> Result<(), String> {
    for _ in 0..1_000 {
        if shard.pending_action_get(run).is_some() {
            return Ok(());
        }
        shard.tick().map_err(|error| error.to_string())?;
        queue
            .drain_all(journal)
            .map_err(|error| error.to_string())?;
    }
    Err("run never reached its action suspension".into())
}

fn next_journal_seq(
    seq: Option<vb_storage::EventSeq>,
) -> Result<Option<vb_storage::EventSeq>, String> {
    match seq {
        Some(value) => value
            .get()
            .checked_add(1)
            .map(vb_storage::EventSeq::new)
            .map(Some)
            .ok_or_else(|| "journal sequence overflow".to_owned()),
        None => Ok(Some(vb_storage::EventSeq::new(1))),
    }
}

#[test]
fn submit_drive_queue_full_after_admission_leaves_resumable_retry()
-> proptest::test_runner::TestCaseResult {
    const QUEUE_CAPACITY: usize = 6;
    const QUEUE_BATCH_SIZE: usize = 6;
    let (journal, queue, adapter, shared) = queued_journal_fixture(
        "vb-runtime-submit-drive-rollback-",
        QUEUE_CAPACITY,
        QUEUE_BATCH_SIZE,
    )
    .map_err(proptest::test_runner::TestCaseError::fail)?;
    let mut shard = Shard::new_with_journal(small_config(), shared)?;
    let run = RunId::new(50_100);
    let workflow = honest_digest_workflow(
        require_workflow("suspended", suspended_workflow())
            .map_err(proptest::test_runner::TestCaseError::fail)?,
    )
    .map_err(proptest::test_runner::TestCaseError::fail)?;
    let contracts = strict_submit_contracts();
    vb_storage::submit_artifact_with_contracts(
        &journal,
        &workflow,
        vb_core::policy::RuntimePolicy::Journaled,
        &contracts,
    )?;
    shard.policy = vb_core::policy::RuntimePolicy::Journaled;
    let filler_run = RunId::new(50_101);
    queue.enqueue_journaled(vb_storage::JournalEvent::RunCancelled {
        run: filler_run,
        seq: vb_storage::EventSeq::ZERO,
        attempt: 1,
        reason: None,
    })?;
    proptest::prop_assert_eq!(queue.pending_profile_counts()?.journaled, 1);

    proptest::prop_assert_eq!(
        shard.enqueue(ShardCommand::SubmitWithInputsAndContracts {
            run,
            workflow: workflow.clone(),
            caps: strict_submit_caps(),
            action_contracts: contracts.clone(),
            inputs: Box::from([(SlotIdx::ZERO, SlotValue::I64(0))])
        }),
        Ok(())
    );
    // The queue has room for one drive unit, so the drive defers instead of failing the tick.
    let result = shard.tick();
    proptest::prop_assert_eq!(result, Ok(true));

    proptest::prop_assert_eq!(shard.active_run_count(), 1);
    proptest::prop_assert_eq!(
        shard.runtime_state_get(run),
        Some(super::super::RuntimeState::Running)
    );
    proptest::prop_assert_eq!(shard.pending_action_get(run), None);
    proptest::prop_assert_eq!(shard.terminal_runs_contains(run), false);
    proptest::prop_assert_eq!(
        shard.journal_sequences.get(&run).copied(),
        Some(vb_storage::EventSeq::new(4))
    );
    proptest::prop_assert_eq!(
        shard.counters().snapshot(),
        crate::counters::CounterSnapshot {
            runs_submitted: 1,
            runs_completed: 0,
            runs_failed: 0,
            steps_executed: 0,
        }
    );
    proptest::prop_assert_eq!(
        shard
            .trace_ring()
            .snapshot_for_run(run, shard.trace_ring().capacity()),
        vec![TraceEvent::RunSubmitted { run }]
    );
    proptest::prop_assert_eq!(queue.pending_profile_counts()?.journaled, 5);
    proptest::prop_assert_eq!(journal.events_for_run(run)?.len(), 0);

    let header_flush = adapter
        .flush_batch()
        .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
    proptest::prop_assert_eq!(header_flush.drained, 5);
    proptest::prop_assert_eq!(header_flush.written, 5);
    let durable_filler = journal.events_for_run(filler_run)?;
    proptest::prop_assert!(
        matches!(durable_filler.as_slice(), [vb_storage::JournalEvent::RunCancelled { run: actual, seq, attempt: 1, reason: None }] if *actual == filler_run && *seq == vb_storage::EventSeq::ZERO),
        "assertion failed: {}",
        stringify!(
            matches!(durable_filler.as_slice(), [vb_storage::JournalEvent::RunCancelled { run: actual, seq, attempt: 1, reason: None }] if *actual == filler_run && *seq == vb_storage::EventSeq::ZERO)
        )
    );
    let durable_header = journal.events_for_run(run)?;
    proptest::prop_assert!(
        matches!(
            durable_header.as_slice(),
            [
                vb_storage::JournalEvent::RunAccepted { seq, .. },
                vb_storage::JournalEvent::RunAdmissionBudget { seq: admission_seq, .. },
                vb_storage::JournalEvent::CompatibilityDecisionEvent { seq: compatibility_seq, .. },
                vb_storage::JournalEvent::RunBudgetOriginEvent { seq: origin_seq, .. },
            ] if *seq == vb_storage::EventSeq::new(0)
                && *admission_seq == vb_storage::EventSeq::new(1)
                && *compatibility_seq == vb_storage::EventSeq::new(2)
                && *origin_seq == vb_storage::EventSeq::new(3)
        ),
        "assertion failed: {}",
        stringify!(matches!(
            durable_header.as_slice(),
            [
                vb_storage::JournalEvent::RunAccepted { seq, .. },
                vb_storage::JournalEvent::RunAdmissionBudget { seq: admission_seq, .. },
                vb_storage::JournalEvent::CompatibilityDecisionEvent { seq: compatibility_seq, .. },
                vb_storage::JournalEvent::RunBudgetOriginEvent { seq: origin_seq, .. },
            ] if *seq == vb_storage::EventSeq::new(0)
                && *admission_seq == vb_storage::EventSeq::new(1)
                && *compatibility_seq == vb_storage::EventSeq::new(2)
                && *origin_seq == vb_storage::EventSeq::new(3)
        ))
    );
    proptest::prop_assert_eq!(
        durable_header.iter().any(|event| matches!(
            event,
            vb_storage::JournalEvent::StepStarted { .. }
                | vb_storage::JournalEvent::ActionScheduledTicket { .. }
                | vb_storage::JournalEvent::RunFailedEvent { .. }
        )),
        false
    );

    proptest::prop_assert_eq!(
        shard.enqueue(ShardCommand::SubmitWithInputsAndContracts {
            run,
            workflow,
            caps: strict_submit_caps(),
            action_contracts: contracts,
            inputs: Box::from([(SlotIdx::ZERO, SlotValue::I64(0))])
        }),
        Ok(())
    );
    proptest::prop_assert_eq!(shard.tick(), Err(RuntimeError::RunAlreadyExists));
    proptest::prop_assert_eq!(shard.enqueue(ShardCommand::Resume { run }), Ok(()));
    // Six queue slots admit one drive unit per tick, so the resume takes several ticks.
    // Each tick is flushed before the next, and the flushes together hold the resume events.
    let mut resume_drained = 0;
    let mut resume_written = 0;
    for _ in 0..16 {
        proptest::prop_assert_eq!(shard.tick(), Ok(true));
        let report = adapter
            .flush_batch()
            .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
        resume_drained += report.drained;
        resume_written += report.written;
        if shard.pending_action_get(run).is_some() {
            break;
        }
    }
    proptest::prop_assert_eq!(
        shard.runtime_state_get(run),
        Some(super::super::RuntimeState::Resumable)
    );
    proptest::prop_assert_eq!(
        shard.pending_action_get(run).map(|ticket| ticket.attempt),
        Some(1)
    );
    proptest::prop_assert_eq!(
        shard.journal_sequences.get(&run).copied(),
        Some(vb_storage::EventSeq::new(7))
    );

    let resume_flush_drained = resume_drained;
    let resume_flush_written = resume_written;
    proptest::prop_assert_eq!(resume_flush_drained, 3);
    proptest::prop_assert_eq!(resume_flush_written, 3);
    let durable_after_resume = journal.events_for_run(run)?;
    proptest::prop_assert_eq!(
        durable_after_resume
            .iter()
            .map(vb_storage::JournalEvent::record_kind)
            .collect::<Vec<_>>(),
        vec![
            vb_storage::RecordKind::RunAccepted,
            vb_storage::RecordKind::RunAdmissionBudget,
            vb_storage::RecordKind::CompatibilityDecision,
            vb_storage::RecordKind::RunBudgetOrigin,
            vb_storage::RecordKind::RunResumed,
            vb_storage::RecordKind::StepStarted,
            vb_storage::RecordKind::ActionScheduledTicket,
        ]
    );
    proptest::prop_assert_eq!(
        durable_after_resume
            .iter()
            .map(vb_storage::JournalEvent::seq)
            .collect::<Vec<_>>(),
        (0..7).map(vb_storage::EventSeq::new).collect::<Vec<_>>()
    );
    proptest::prop_assert_eq!(
        durable_after_resume
            .iter()
            .filter(|event| matches!(event, vb_storage::JournalEvent::RunResumed { .. }))
            .count(),
        1
    );
    proptest::prop_assert_eq!(
        durable_after_resume
            .iter()
            .filter(|event| matches!(event, vb_storage::JournalEvent::RunFailedEvent { .. }))
            .count(),
        0
    );
    proptest::prop_assert_eq!(
        durable_after_resume
            .iter()
            .filter(|event| matches!(
                event,
                vb_storage::JournalEvent::ActionScheduledTicket { .. }
            ))
            .count(),
        1
    );
    Ok(())
}

#[test]
fn retry_now_action_failure_queue_full_preserves_post_failure_state()
-> proptest::test_runner::TestCaseResult {
    const QUEUE_CAPACITY: usize = 16;
    const QUEUE_BATCH_SIZE: usize = 16;
    let (journal, queue, adapter, shared) = queued_journal_fixture(
        "vb-runtime-retry-post-failure-",
        QUEUE_CAPACITY,
        QUEUE_BATCH_SIZE,
    )
    .map_err(proptest::test_runner::TestCaseError::fail)?;
    let mut shard = Shard::new_with_journal(small_config(), shared)?;
    let run = RunId::new(50_070);
    submit_run(
        &mut shard,
        run,
        retry_workflow().map_err(proptest::test_runner::TestCaseError::fail)?,
        &[(SlotIdx::ZERO, SlotValue::I64(0))],
    );
    adapter.drain_all()?;
    let filled_counts = fill_queue_to_one_free_slot(&queue, QUEUE_CAPACITY, 50_071)
        .map_err(proptest::test_runner::TestCaseError::fail)?;
    proptest::prop_assert_eq!(filled_counts, QUEUE_CAPACITY - 1);

    let seq_before = shard.journal_sequences.get(&run).copied();
    let trace_before = shard
        .trace_ring()
        .snapshot_for_run(run, shard.trace_ring().capacity());
    let counters_before = shard.counters().snapshot();
    let active_before = shard.active_run_count();
    let durable_before = journal.events_for_run(run)?;
    let ticket = pending_ticket(&shard, run, StepIdx::new(1), 1)?;

    proptest::prop_assert_eq!(
        shard.enqueue(ShardCommand::ActionFailed {
            ticket,
            failure: retryable_failure(),
        }),
        Ok(())
    );
    // The drive stops before a unit that might not fit, so the tick defers instead of failing.
    let result = shard.tick();
    proptest::prop_assert_eq!(result, Ok(true));

    let state_after = shard.run_state_get(run).ok_or_else(|| {
        proptest::test_runner::TestCaseError::fail(
            "run must remain active after rejected retry drive",
        )
    })?;
    proptest::prop_assert_eq!(state_after.action_attempts.get(1).copied(), Some(2));
    proptest::prop_assert_eq!(state_after.frame.pc(), StepIdx::new(1));
    proptest::prop_assert_eq!(shard.pending_action_get(run), None);
    proptest::prop_assert_eq!(
        shard.runtime_state_get(run),
        Some(super::super::RuntimeState::Running)
    );
    proptest::prop_assert_eq!(shard.counters().snapshot(), counters_before);
    proptest::prop_assert_eq!(shard.active_run_count(), active_before);
    proptest::prop_assert_eq!(
        shard.journal_sequences.get(&run).copied(),
        next_journal_seq(seq_before).map_err(proptest::test_runner::TestCaseError::fail)?
    );
    let trace_after = shard
        .trace_ring()
        .snapshot_for_run(run, shard.trace_ring().capacity());
    proptest::prop_assert_eq!(trace_after.len(), trace_before.len() + 1);
    proptest::prop_assert!(
        trace_after.iter().any(|event| {
            matches!(event, TraceEvent::ActionFailed { run: event_run, step, .. }
            if *event_run == run && *step == StepIdx::new(1))
        }),
        "assertion failed: {}",
        stringify!(trace_after.iter().any(|event| {
            matches!(event, TraceEvent::ActionFailed { run: event_run, step, .. }
            if *event_run == run && *step == StepIdx::new(1))
        }))
    );
    proptest::prop_assert_eq!(queue.pending_profile_counts()?.journaled, QUEUE_CAPACITY);
    proptest::prop_assert_eq!(journal.events_for_run(run)?, durable_before);

    let rejected_flush = adapter
        .flush_batch()
        .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
    proptest::prop_assert_eq!(rejected_flush.drained, QUEUE_CAPACITY);
    proptest::prop_assert_eq!(rejected_flush.written, QUEUE_CAPACITY);
    let durable_after_rejected_flush = journal.events_for_run(run)?;
    proptest::prop_assert_eq!(
        durable_after_rejected_flush
            .iter()
            .filter(|event| matches!(event, vb_storage::JournalEvent::ActionFailedEvent { .. }))
            .count(),
        1
    );
    proptest::prop_assert_eq!(
        durable_after_rejected_flush
            .iter()
            .filter(|event| {
                matches!(event, vb_storage::JournalEvent::StepStarted { run: event_run, step, .. }
                    if *event_run == run && *step == StepIdx::new(1))
            })
            .count(),
        1,
        "failed retry drive must not append a second StepStarted for the retried action"
    );
    proptest::prop_assert_eq!(
        durable_after_rejected_flush
            .iter()
            .filter(|event| {
                matches!(event, vb_storage::JournalEvent::ActionScheduledTicket { run: event_run, .. }
                    if *event_run == run)
            })
            .count(),
        1,
        "failed retry drive must not append the attempt-2 ActionScheduledTicket"
    );

    proptest::prop_assert_eq!(shard.enqueue(ShardCommand::Resume { run }), Ok(()));
    // The retry is scheduled over as many flushed ticks as the six-slot queue needs.
    for _ in 0..16 {
        proptest::prop_assert_eq!(shard.tick(), Ok(true));
        if shard.pending_action_get(run).is_some() {
            break;
        }
        adapter
            .flush_batch()
            .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
    }
    proptest::prop_assert_eq!(
        shard.pending_action_get(run).map(|pending| pending.attempt),
        Some(2)
    );
    proptest::prop_assert_eq!(
        shard
            .run_state_get(run)
            .and_then(|state| state.action_attempts.get(1).copied()),
        Some(2)
    );
    let retry_flush = adapter
        .flush_batch()
        .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
    proptest::prop_assert_eq!(retry_flush.written, retry_flush.drained);
    Ok(())
}

#[test]
fn drive_handler_action_failure_queue_full_preserves_post_failure_state()
-> proptest::test_runner::TestCaseResult {
    const QUEUE_CAPACITY: usize = 16;
    const QUEUE_BATCH_SIZE: usize = 16;
    let (journal, queue, adapter, shared) = queued_journal_fixture(
        "vb-runtime-handler-post-failure-",
        QUEUE_CAPACITY,
        QUEUE_BATCH_SIZE,
    )
    .map_err(proptest::test_runner::TestCaseError::fail)?;
    let mut shard = Shard::new_with_journal(small_config(), shared)?;
    let run = RunId::new(50_080);
    submit_run(
        &mut shard,
        run,
        require_workflow("error_handler", error_handler_workflow())
            .map_err(proptest::test_runner::TestCaseError::fail)?,
        &[(SlotIdx::ZERO, SlotValue::I64(0))],
    );
    let filled_counts = fill_queue_to_one_free_slot(&queue, QUEUE_CAPACITY, 50_081)
        .map_err(proptest::test_runner::TestCaseError::fail)?;
    proptest::prop_assert_eq!(filled_counts, QUEUE_CAPACITY - 1);
    let counters_before = shard.counters().snapshot();
    let seq_before = shard.journal_sequences.get(&run).copied();
    let trace_before = shard
        .trace_ring()
        .snapshot_for_run(run, shard.trace_ring().capacity());
    let durable_before = journal.events_for_run(run)?;
    let ticket = pending_ticket(&shard, run, StepIdx::new(1), 1)?;

    proptest::prop_assert_eq!(
        shard.enqueue(ShardCommand::ActionFailed {
            ticket,
            failure: non_retryable_failure(),
        }),
        Ok(())
    );
    // The handler drive stops before a unit that might not fit, so the tick defers.
    let result = shard.tick();
    proptest::prop_assert_eq!(result, Ok(true));

    let state_after = shard.run_state_get(run).ok_or_else(|| {
        proptest::test_runner::TestCaseError::fail(
            "run must remain active after rejected handler drive",
        )
    })?;
    proptest::prop_assert_eq!(state_after.frame.pc(), StepIdx::new(2));
    proptest::prop_assert_eq!(shard.pending_action_get(run), None);
    proptest::prop_assert_eq!(shard.terminal_runs_contains(run), false);
    proptest::prop_assert_eq!(shard.counters().snapshot(), counters_before);
    proptest::prop_assert_eq!(
        shard.journal_sequences.get(&run).copied(),
        next_journal_seq(seq_before).map_err(proptest::test_runner::TestCaseError::fail)?
    );
    let trace_after = shard
        .trace_ring()
        .snapshot_for_run(run, shard.trace_ring().capacity());
    proptest::prop_assert_eq!(trace_after.len(), trace_before.len() + 1);
    proptest::prop_assert!(
        trace_after.iter().any(|event| {
            matches!(event, TraceEvent::ActionFailed { run: event_run, step, .. }
            if *event_run == run && *step == StepIdx::new(1))
        }),
        "assertion failed: {}",
        stringify!(trace_after.iter().any(|event| {
            matches!(event, TraceEvent::ActionFailed { run: event_run, step, .. }
            if *event_run == run && *step == StepIdx::new(1))
        }))
    );
    proptest::prop_assert_eq!(journal.events_for_run(run)?, durable_before);

    let rejected_flush = adapter
        .flush_batch()
        .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
    proptest::prop_assert_eq!(rejected_flush.drained, QUEUE_CAPACITY);
    proptest::prop_assert_eq!(rejected_flush.written, QUEUE_CAPACITY);
    let durable_after_rejected_flush = journal.events_for_run(run)?;
    proptest::prop_assert_eq!(
        durable_after_rejected_flush
            .iter()
            .filter(|event| matches!(event, vb_storage::JournalEvent::ActionFailedEvent { .. }))
            .count(),
        1
    );
    proptest::prop_assert_eq!(
        durable_after_rejected_flush.iter().any(|event| {
            matches!(event, vb_storage::JournalEvent::StepStarted { run: event_run, step, .. }
                if *event_run == run && *step == StepIdx::new(2))
        }),
        false,
        "failed handler drive must not append handler StepStarted"
    );
    proptest::prop_assert_eq!(
        durable_after_rejected_flush.iter().any(|event| {
            matches!(event, vb_storage::JournalEvent::RunFinished { run: event_run, .. }
                if *event_run == run)
        }),
        false,
        "failed handler drive must not append RunFinished"
    );

    proptest::prop_assert_eq!(shard.enqueue(ShardCommand::Resume { run }), Ok(()));
    proptest::prop_assert_eq!(shard.tick(), Ok(true));
    proptest::prop_assert_eq!(shard.active_run_count(), 0);
    proptest::prop_assert_eq!(shard.terminal_runs_contains(run), true);
    proptest::prop_assert_eq!(shard.counters().snapshot().runs_completed, 1);
    let retry_flush = adapter
        .flush_batch()
        .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
    proptest::prop_assert_eq!(retry_flush.written, retry_flush.drained);
    Ok(())
}

#[test]
fn finish_run_append_failure_reports_rollback_failure() -> proptest::test_runner::TestCaseResult {
    struct RejectRunFinishedJournal;
    impl crate::journal::RuntimeJournal for RejectRunFinishedJournal {
        fn append(&self, event: RuntimeJournalEvent) -> crate::RuntimeResult<()> {
            self.append_sequenced(event, vb_storage::EventSeq::ZERO)
        }
        fn append_sequenced(
            &self,
            event: RuntimeJournalEvent,
            _seq: vb_storage::EventSeq,
        ) -> crate::RuntimeResult<()> {
            if matches!(event, RuntimeJournalEvent::RunFinished { .. }) {
                return Err(RuntimeError::StorageJournalAppend {
                    source: std::sync::Arc::new(vb_storage::JournalError::QueueFull),
                });
            }
            Ok(())
        }
        fn probe(&self) -> crate::RuntimeResult<()> {
            Ok(())
        }
    }

    let shared: SharedRuntimeJournal = std::sync::Arc::new(RejectRunFinishedJournal);
    let mut config = small_config();
    config.max_active_runs = 1;
    let mut shard = Shard::new_with_journal(config, shared)?;
    let run = RunId::new(50_090);
    let workflow = require_workflow("finished", finished_workflow())
        .map_err(proptest::test_runner::TestCaseError::fail)?;
    let state = crate::shard::helpers::make_run_state(workflow, run).ok_or_else(|| {
        proptest::test_runner::TestCaseError::fail("run state fixture must build")
    })?;
    shard.admit_run_state(run, state, super::super::RuntimeState::Initial)?;
    let state = shard.take_run_state(run)?;
    shard.seed_journal_sequence(run, vb_storage::EventSeq::ZERO)?;
    shard.max_active_runs = 0;
    let result = shard.finish_run(run, state);

    match result {
        Err(RuntimeError::RollbackFailed {
            operation,
            primary,
            rollback,
        }) => {
            proptest::prop_assert_eq!(operation, "finish_run");
            proptest::prop_assert!(
                matches!(
                    primary.as_ref(),
                    RuntimeError::StorageJournalAppend { source }
                        if matches!(source.as_ref(), vb_storage::JournalError::QueueFull)
                ),
                "assertion failed: {}",
                stringify!(matches!(
                    primary.as_ref(),
                    RuntimeError::StorageJournalAppend { source }
                        if matches!(source.as_ref(), vb_storage::JournalError::QueueFull)
                ))
            );
            proptest::prop_assert!(
                matches!(
                    rollback.as_ref(),
                    RuntimeError::ActiveRunCapacityExceeded { capacity: 0 }
                ),
                "assertion failed: {}",
                stringify!(matches!(
                    rollback.as_ref(),
                    RuntimeError::ActiveRunCapacityExceeded { capacity: 0 }
                ))
            );
            Ok(())
        }
        other => Err(proptest::test_runner::TestCaseError::fail(format!(
            "expected rollback-combined error, got {other:?}"
        ))),
    }
}

#[test]
fn handle_action_completion_returns_run_not_found_when_run_missing()
-> proptest::test_runner::TestCaseResult {
    let mut shard = Shard::new(small_config())?;
    let output = ActionOutputReady {
        output_slot: SlotIdx::ZERO,
        value: SlotValue::I64(7),
        taint: Taint::Clean,
        encoded_len: 2,
    };
    proptest::prop_assert_eq!(
        shard.enqueue(ShardCommand::ActionCompleted {
            ticket: make_ticket(RunId::new(420), StepIdx::ZERO, 1),
            output,
        }),
        Ok(())
    );
    proptest::prop_assert_eq!(shard.tick(), Err(RuntimeError::RunNotFound));
    Ok(())
}

#[test]
fn handle_action_completion_returns_run_not_found_when_run_cancelled()
-> proptest::test_runner::TestCaseResult {
    let mut shard = Shard::new(small_config())?;
    let Some(wf) = suspended_workflow() else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let run = RunId::new(421);
    submit_run(&mut shard, run, wf, &[(SlotIdx::ZERO, SlotValue::I64(0))]);
    proptest::prop_assert_eq!(
        shard.enqueue(ShardCommand::Cancel { run, reason: None }),
        Ok(())
    );
    proptest::prop_assert_eq!(shard.tick(), Ok(true));
    let output = ActionOutputReady {
        output_slot: SlotIdx::ZERO,
        value: SlotValue::I64(7),
        taint: Taint::Clean,
        encoded_len: 2,
    };
    proptest::prop_assert_eq!(
        shard.enqueue(ShardCommand::ActionCompleted {
            ticket: make_ticket(run, StepIdx::ZERO, 1),
            output,
        }),
        Ok(())
    );
    proptest::prop_assert_eq!(shard.tick(), Err(RuntimeError::RunNotFound));
    Ok(())
}

#[test]
fn handle_action_completion_returns_run_not_found_when_run_finished()
-> proptest::test_runner::TestCaseResult {
    let mut shard = Shard::new(small_config())?;
    let Some(wf) = finished_workflow() else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let run = RunId::new(422);
    proptest::prop_assert_eq!(
        shard.enqueue(ShardCommand::SubmitWithContracts {
            run,
            workflow: wf,
            caps: crate::shard::tests::test_fixtures::contract_capability_for(ActionId::new(0)),
            action_contracts: crate::shard::tests::test_fixtures::contracts_through(ActionId::new(
                0
            )),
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
    proptest::prop_assert_eq!(
        shard.enqueue(ShardCommand::ActionCompleted {
            ticket: make_ticket(run, StepIdx::ZERO, 1),
            output,
        }),
        Ok(())
    );
    proptest::prop_assert_eq!(shard.tick(), Err(RuntimeError::RunNotFound));
    Ok(())
}

#[test]
fn handle_action_failure_returns_run_not_found_when_run_missing()
-> proptest::test_runner::TestCaseResult {
    let mut shard = Shard::new(small_config())?;
    proptest::prop_assert_eq!(
        shard.enqueue(ShardCommand::ActionFailed {
            ticket: make_ticket(RunId::new(430), StepIdx::ZERO, 1),
            failure: non_retryable_failure(),
        }),
        Ok(())
    );
    proptest::prop_assert_eq!(shard.tick(), Err(RuntimeError::RunNotFound));
    Ok(())
}

#[test]
fn handle_action_failure_returns_stale_attempt_when_attempt_mismatch()
-> proptest::test_runner::TestCaseResult {
    let mut shard = Shard::new(small_config())?;
    let Some(wf) = suspended_workflow() else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let run = RunId::new(431);
    submit_run(&mut shard, run, wf, &[(SlotIdx::ZERO, SlotValue::I64(0))]);
    let Some(state) = shard.run_state_get_mut(run) else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    if let Some(attempt) = state.action_attempts.get_mut(0) {
        *attempt = 3;
    }
    proptest::prop_assert_eq!(
        shard.enqueue(ShardCommand::ActionFailed {
            ticket: make_ticket(run, StepIdx::ZERO, 1),
            failure: non_retryable_failure(),
        }),
        Ok(())
    );
    proptest::prop_assert_eq!(
        shard.tick(),
        Err(RuntimeError::StaleAttempt {
            incoming: 1,
            current: 3,
        })
    );
    Ok(())
}
