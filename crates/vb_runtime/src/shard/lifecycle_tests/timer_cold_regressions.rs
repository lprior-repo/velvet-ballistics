fn strict_cold_timer_runtime(
    journal: std::sync::Arc<vb_storage::FjallJournal>,
) -> crate::RuntimeResult<crate::runtime::Runtime> {
    crate::runtime::Runtime::new(
        std::num::NonZeroUsize::MIN,
        ShardConfig {
            policy: vb_core::RuntimePolicy::Strict,
            ..ShardConfig::default()
        },
        crate::journal::StorageRuntimeJournal::shared_strict(journal),
    )
}

#[derive(Debug, PartialEq, Eq)]
struct ColdTimerJournalSnapshot {
    events: Vec<vb_storage::JournalEvent>,
    records: Vec<(vb_storage::EventSeq, Vec<u8>)>,
}

fn cold_timer_events(
    journal: &vb_storage::FjallJournal,
    run: RunId,
) -> Result<ColdTimerJournalSnapshot, proptest::test_runner::TestCaseError> {
    let events = journal.events_for_run_full(run)?;
    let records = events
        .iter()
        .map(|event| {
            proptest::prop_assert_eq!(event.run_id(), run);
            let seq = event.seq();
            let bytes = journal
                .get_event_bytes(run, seq)?
                .ok_or_else(|| format!("missing stored event for {run:?} at {seq:?}"))
                .map_err(proptest::test_runner::TestCaseError::fail)?;
            Ok((seq, bytes))
        })
        .collect::<Result<Vec<_>, proptest::test_runner::TestCaseError>>()?;
    proptest::prop_assert_eq!(records.len(), events.len());
    proptest::prop_assert!(records.is_sorted_by(|first, second| first.0.get() < second.0.get()));
    Ok(ColdTimerJournalSnapshot { events, records })
}

fn cold_timer_schedule_generation(
    events: &[vb_storage::JournalEvent],
    run: RunId,
    step: StepIdx,
    kind: PendingTimerKind,
) -> Result<u64, proptest::test_runner::TestCaseError> {
    let schedules = events
        .iter()
        .filter(|event| matches!((kind, event),
            (PendingTimerKind::Wait, vb_storage::JournalEvent::WaitScheduledEvent { run: found, step: found_step, .. })
            | (PendingTimerKind::Ask, vb_storage::JournalEvent::AskScheduledEvent { run: found, step: found_step, .. })
                if *found == run && *found_step == step))
        .map(vb_storage::JournalEvent::seq)
        .collect::<Vec<_>>();
    proptest::prop_assert_eq!(schedules.len(), 1);
    schedules
        .first()
        .and_then(|seq| seq.get().checked_add(1))
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("timer generation"))
}

fn assert_current_cold_admission(
    events: &[vb_storage::JournalEvent],
    run: RunId,
    artifact: &vb_storage::AcceptedArtifact,
    expected_budget: vb_core::AggregateResourceBudget,
) -> proptest::test_runner::TestCaseResult {
    let input = vb_storage::inputs::compute_input_digest(&[])?;
    proptest::prop_assert!(expected_budget.max_timer_entries > 0);
    proptest::prop_assert_eq!(events.iter().filter(|event| matches!(event,
        vb_storage::JournalEvent::RunAdmissionBudget { run: found, artifact_digest, input_digest, policy_pin, policy, budget, .. }
            if *found == run && *artifact_digest == artifact.digest
                && *input_digest == vb_storage::RunInputBinding::Digest(input)
                && *policy_pin == vb_storage::RunPolicyPin::Pinned(artifact.policy_digest)
                && *policy == vb_core::RuntimePolicy::Strict && *budget == expected_budget)).count(), 1);
    proptest::prop_assert_eq!(
        events
            .iter()
            .filter(|event| matches!(event,
        vb_storage::JournalEvent::RunBudgetOriginEvent { run: found, started_millis, .. }
            if *found == run && *started_millis > 0))
            .count(),
        1
    );
    Ok(())
}

fn timed_cold_workflow(
    workflow: CompiledWorkflow,
    duration: std::time::Duration,
) -> Result<CompiledWorkflow, proptest::test_runner::TestCaseError> {
    let mut parts = workflow.to_parts();
    // Both Ask fixtures store SymbolId(1) in the suspended frame. A symbol
    // count bounds the ID but only the artifact's source table seeds the store.
    if let Some(ConstValue::Symbol(prompt)) = parts.constants.first() {
        use vb_core::workflow::source_metadata::WorkflowSourceMetadata;
        proptest::prop_assert_eq!(*prompt, vb_core::SymbolId::new(1));
        proptest::prop_assert_eq!(parts.symbols_count, 2);
        parts.source_metadata = Some(Box::new(WorkflowSourceMetadata::try_new(
            Box::new(["answer".into(), "Continue?".into()]),
            Box::new([]),
        )?));
    }
    proptest::prop_assert_eq!(
        parts
            .constants
            .iter()
            .filter(|value| matches!(value, ConstValue::I64(10)))
            .count(),
        1
    );
    let timeout = parts
        .constants
        .iter_mut()
        .find(|value| matches!(value, ConstValue::I64(10)))
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("fixture timeout constant"))?;
    *timeout = ConstValue::I64(i64::try_from(duration.as_millis())?);
    honest_digest_workflow(CompiledWorkflow::try_from_parts(parts)?)
        .map_err(proptest::test_runner::TestCaseError::fail)
}

/// One host clock across a restart: the wall clock and the monotonic clock advance
/// together, and the process reads both only through this pair.
struct ColdTimerClock {
    instant: std::time::Instant,
    wall_ms: u64,
}

impl ColdTimerClock {
    fn now() -> Result<Self, proptest::test_runner::TestCaseError> {
        Ok(Self {
            instant: std::time::Instant::now(),
            wall_ms: crate::shard::helpers::wall_clock_millis_since_epoch()
                .ok_or_else(|| proptest::test_runner::TestCaseError::fail("wall clock"))?,
        })
    }

    fn instant_at(
        &self,
        elapsed: std::time::Duration,
    ) -> Result<std::time::Instant, proptest::test_runner::TestCaseError> {
        self.instant
            .checked_add(elapsed)
            .ok_or_else(|| proptest::test_runner::TestCaseError::fail("test instant"))
    }

    fn at<R>(
        &self,
        elapsed: std::time::Duration,
        f: impl FnOnce() -> Result<R, proptest::test_runner::TestCaseError>,
    ) -> Result<R, proptest::test_runner::TestCaseError> {
        let wall_ms = self
            .wall_ms
            .checked_add(u64::try_from(elapsed.as_millis())?)
            .ok_or_else(|| proptest::test_runner::TestCaseError::fail("test wall clock"))?;
        crate::shard::helpers::timer::with_test_time(self.instant_at(elapsed)?, Some(wall_ms), f)
    }
}

struct ColdTimerFixture {
    original_ask: Option<crate::shard::AskTicket>,
    runtime: crate::runtime::Runtime,
    journal: std::sync::Arc<vb_storage::FjallJournal>,
    _directory: tempfile::TempDir,
}

fn hydrate_strict_cold_timer(
    workflow: CompiledWorkflow,
    run: RunId,
    step: StepIdx,
    kind: PendingTimerKind,
    timeout: std::time::Duration,
) -> Result<ColdTimerFixture, proptest::test_runner::TestCaseError> {
    let workflow = timed_cold_workflow(workflow, timeout)?;
    let expected_budget = vb_core::AggregateResourceBudget::from_workflow(&workflow)?;
    let directory = tempfile::tempdir()?;
    let clock = ColdTimerClock::now()?;
    let (before, generation, original_ask) = clock.at(std::time::Duration::ZERO, || {
        let journal = std::sync::Arc::new(vb_storage::FjallJournal::open(directory.path(), None)?);
        let artifact = vb_storage::submit_artifact_with_contracts(
            &journal,
            &workflow,
            vb_core::RuntimePolicy::Strict,
            &[],
        )?;
        let mut runtime = strict_cold_timer_runtime(journal.clone())?;
        runtime.submit_direct(run, workflow)?;
        proptest::prop_assert_eq!(runtime.tick_all(), Ok(true));
        let events = cold_timer_events(&journal, run)?;
        assert_current_cold_admission(&events.events, run, &artifact, expected_budget)?;
        let generation = cold_timer_schedule_generation(&events.events, run, step, kind)?;
        let entry = runtime.capture_timer_entry(run)?;
        proptest::prop_assert_eq!(
            (entry.run, entry.kind, entry.generation),
            (run, kind, generation)
        );
        Ok::<_, proptest::test_runner::TestCaseError>((
            events,
            generation,
            runtime.lookup_pending_ask_ticket(run, step),
        ))
    })?;
    let journal = std::sync::Arc::new(vb_storage::FjallJournal::open(directory.path(), None)?);
    let mut runtime = strict_cold_timer_runtime(journal.clone())?;
    let down = timeout.checked_div(2).unwrap_or_default();
    clock.at(down, || {
        runtime.recover_and_resume(run)?;
        proptest::prop_assert_eq!(runtime.tick_all(), Ok(true));
        Ok(())
    })?;
    proptest::prop_assert_eq!(cold_timer_events(&journal, run)?, before);
    let boundary = runtime.pending_boundary_snapshot(8);
    proptest::prop_assert_eq!(boundary.pending_timer_count(), 1);
    let shard = boundary
        .shards()
        .first()
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("shard snapshot"))?;
    let timer = shard
        .pending_timers()
        .first()
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("timer snapshot"))?;
    let entry = runtime.capture_timer_entry(run)?;
    proptest::prop_assert_eq!(
        (
            timer.run_id(),
            timer.step(),
            timer.kind(),
            timer.generation()
        ),
        (run, step, kind, generation)
    );
    proptest::prop_assert_eq!(
        (entry.run, entry.kind, entry.generation, entry.deadline),
        (run, kind, generation, timer.deadline())
    );
    let original = clock.instant_at(timeout)?;
    let rounding = original
        .checked_add(std::time::Duration::from_millis(1))
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("latest deadline"))?;
    proptest::prop_assert!(
        original <= timer.deadline() && timer.deadline() <= rounding,
        "the restart moved the deadline by {:?}",
        timer.deadline().saturating_duration_since(original)
    );
    proptest::prop_assert!(
        matches!(runtime.snapshot_run(run, 1), Ok(InspectResponse::Found(found)) if found.run == run && found.pc == step)
    );
    Ok(ColdTimerFixture {
        original_ask,
        runtime,
        journal,
        _directory: directory,
    })
}

// This admitted Ask has room for a retry. Like the live TFK commit, its cold
// timeout must publish the checkpoint in addition to the two failure rows.
fn assert_cold_ask_failure(
    suffix: &[vb_storage::JournalEvent],
    run: RunId,
    step: StepIdx,
) -> proptest::test_runner::TestCaseResult {
    use vb_storage::JournalEvent;
    let [
        JournalEvent::AskTimedOutEvent { seq: timeout, .. },
        JournalEvent::RunFailedEvent { seq: failure, .. },
        JournalEvent::RetryCheckpoint {
            run: owner,
            step: retry,
            attempt: 2,
            seq,
            payload_digest,
            payload,
        },
    ] = suffix
    else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "expected exactly AskTimedOut, RunFailed and RetryCheckpoint",
        ));
    };
    proptest::prop_assert!(
        matches!(
            suffix.get(..2),
            Some([
                JournalEvent::AskTimedOutEvent { run: timed_out, step: expired, attempt: 1, .. },
                JournalEvent::RunFailedEvent { run: failed, attempt: 1, .. },
            ]) if *timed_out == run && *failed == run && *expired == step
        ),
        "the atomic Ask timeout and failure must immediately follow suspension"
    );
    proptest::prop_assert_eq!((*owner, *retry), (run, step));
    proptest::prop_assert_eq!(timeout.get().checked_add(1), Some(failure.get()));
    proptest::prop_assert_eq!(failure.get().checked_add(1), Some(seq.get()));
    proptest::prop_assert_eq!(*blake3::hash(payload).as_bytes(), *payload_digest);
    let checkpoint = crate::run_checkpoint::decode_checkpoint_payload(payload)?;
    proptest::prop_assert_eq!(checkpoint.prior_seq, failure.get());
    proptest::prop_assert_eq!(checkpoint.run_id, run);
    proptest::prop_assert_eq!(checkpoint.retry_step, step);
    proptest::prop_assert_eq!(checkpoint.run_attempt.get(), 2);
    Ok(())
}

fn strict_cold_timer_case(
    workflow: CompiledWorkflow,
    run: RunId,
    step: StepIdx,
    kind: PendingTimerKind,
) -> proptest::test_runner::TestCaseResult {
    let ColdTimerFixture {
        mut runtime,
        journal,
        _directory,
        ..
    } = hydrate_strict_cold_timer(workflow, run, step, kind, std::time::Duration::ZERO)?;
    let suspended = cold_timer_events(&journal, run)?;
    let entry = runtime.capture_timer_entry(run)?;
    proptest::prop_assert!(entry.deadline <= std::time::Instant::now());
    runtime.timer_entry_fired(entry)?;
    proptest::prop_assert_eq!(runtime.tick_all(), Ok(true));
    proptest::prop_assert_eq!(
        runtime.pending_boundary_snapshot(8).pending_timer_count(),
        0
    );
    proptest::prop_assert!(
        matches!(
            runtime.snapshot_run(run, 2),
            Ok(InspectResponse::NotFound { .. })
        ),
        "assertion failed: {}",
        stringify!(matches!(
            runtime.snapshot_run(run, 2),
            Ok(InspectResponse::NotFound { .. })
        ))
    );
    let events = cold_timer_events(&journal, run)?;
    proptest::prop_assert_eq!(
        events.events.get(..suspended.events.len()),
        Some(suspended.events.as_slice())
    );
    proptest::prop_assert_eq!(
        events.records.get(..suspended.records.len()),
        Some(suspended.records.as_slice())
    );
    proptest::prop_assert_eq!(events.events.iter().filter(|event| matches!((kind, event),
        (PendingTimerKind::Wait, vb_storage::JournalEvent::WaitResolvedEvent { run: found, step: found_step, .. })
        | (PendingTimerKind::Ask, vb_storage::JournalEvent::AskTimedOutEvent { run: found, step: found_step, .. })
            if *found == run && *found_step == step)).count(), 1);
    if kind == PendingTimerKind::Ask {
        let suffix = events
            .events
            .get(suspended.events.len()..)
            .ok_or_else(|| proptest::test_runner::TestCaseError::fail("lost suspension prefix"))?;
        assert_cold_ask_failure(suffix, run, step)?;
    }
    let counters = runtime.counters_snapshot();
    proptest::prop_assert_eq!(runtime.tick_all(), Ok(true));
    proptest::prop_assert_eq!(cold_timer_events(&journal, run)?, events);
    proptest::prop_assert_eq!(runtime.counters_snapshot(), counters);
    Ok(())
}

#[test]
fn strict_fjall_legacy_standalone_ask_timeout_is_terminal_on_cold_recovery()
-> proptest::test_runner::TestCaseResult {
    use proptest::test_runner::TestCaseError;
    let run = RunId::new(84_064);
    let step = StepIdx::new(2);
    let ColdTimerFixture {
        runtime,
        journal,
        _directory,
        ..
    } = hydrate_strict_cold_timer(
        ask_workflow().ok_or_else(|| TestCaseError::fail("ask workflow"))?,
        run,
        step,
        PendingTimerKind::Ask,
        std::time::Duration::from_secs(10),
    )?;
    let events = journal.events_for_run_full(run)?;
    let seq = events
        .last()
        .and_then(|event| event.seq().get().checked_add(1))
        .ok_or_else(|| TestCaseError::fail("sequence after Ask schedule"))?;
    let mut batch = journal.batch();
    batch.append_event(&vb_storage::JournalEvent::AskTimedOutEvent {
        run,
        step,
        seq: vb_storage::EventSeq::new(seq),
        attempt: 1,
    })?;
    batch.commit()?;
    let expected = cold_timer_events(&journal, run)?;
    drop(runtime);
    drop(journal);
    let journal = std::sync::Arc::new(vb_storage::FjallJournal::open(_directory.path(), None)?);
    let mut runtime = strict_cold_timer_runtime(journal.clone())?;
    proptest::prop_assert_eq!(
        runtime.recover_and_resume(run),
        Err(RuntimeError::RecoveryCannotResume {
            reason: "terminal_state".into(),
        })
    );
    proptest::prop_assert_eq!(runtime.tick_all(), Ok(true));
    proptest::prop_assert_eq!(
        runtime.pending_boundary_snapshot(8).pending_timer_count(),
        0
    );
    proptest::prop_assert_eq!(cold_timer_events(&journal, run)?, expected);
    Ok(())
}

#[test]
fn strict_fjall_cold_parallel_wait_retains_exact_occupancy() -> proptest::test_runner::TestCaseResult
{
    crate::shard::helpers::timer::with_test_time(std::time::Instant::now(), Some(1_000), || {
        let run = RunId::new(84_047);
        let dir = tempfile::tempdir()?;
        let workflow = honest_digest_workflow(
            parallel_together_workflow()
                .ok_or_else(|| proptest::test_runner::TestCaseError::fail("parallel fixture"))?,
        )
        .map_err(proptest::test_runner::TestCaseError::fail)?;
        let prefix = {
            let journal = std::sync::Arc::new(vb_storage::FjallJournal::open(dir.path(), None)?);
            vb_storage::submit_artifact_with_contracts(
                &journal,
                &workflow,
                vb_core::RuntimePolicy::Strict,
                &[],
            )?;
            let mut live = strict_cold_timer_runtime(journal.clone())?;
            live.submit_direct(run, workflow)?;
            live.tick_all()?;
            let frame = &live.inspect_run_state(run)?.frame;
            proptest::prop_assert_eq!((frame.executed(), frame.parallel_in_flight()), (4, 2));
            proptest::prop_assert_eq!(live.capture_timer_entry(run)?.kind, PendingTimerKind::Wait);
            cold_timer_events(&journal, run)?
        };
        let journal = std::sync::Arc::new(vb_storage::FjallJournal::open(dir.path(), None)?);
        let mut cold = strict_cold_timer_runtime(journal.clone())?;
        cold.recover_and_resume(run)?;
        cold.tick_all()?;
        let recovered = &cold.inspect_run_state(run)?.frame;
        proptest::prop_assert_eq!(
            (recovered.executed(), recovered.parallel_in_flight()),
            (4, 2)
        );
        let entry = cold.capture_timer_entry(run)?;
        proptest::prop_assert_eq!(
            (entry.kind, entry.run, recovered.pc()),
            (PendingTimerKind::Wait, run, StepIdx::new(3))
        );
        let boundary = cold.pending_boundary_snapshot(8);
        proptest::prop_assert_eq!(
            (boundary.active_run_count(), boundary.pending_timer_count()),
            (1, 1)
        );
        proptest::prop_assert_eq!(cold_timer_events(&journal, run)?, prefix);
        Ok(())
    })
}

#[test]
fn strict_fjall_cold_wait_hydrates_authority_without_journal_change_then_resolves_once()
-> proptest::test_runner::TestCaseResult {
    strict_cold_timer_case(
        timer_wait_workflow()
            .ok_or("wait workflow")
            .map_err(proptest::test_runner::TestCaseError::fail)?,
        RunId::new(84_040),
        StepIdx::new(1),
        PendingTimerKind::Wait,
    )
}

#[test]
fn strict_fjall_cold_ask_hydrates_authority_without_journal_change_then_times_out_once()
-> proptest::test_runner::TestCaseResult {
    strict_cold_timer_case(
        timer_ask_workflow()
            .ok_or("ask workflow")
            .map_err(proptest::test_runner::TestCaseError::fail)?,
        RunId::new(84_041),
        StepIdx::new(2),
        PendingTimerKind::Ask,
    )
}

#[test]
fn strict_fjall_cold_wait_keeps_its_original_deadline() -> proptest::test_runner::TestCaseResult {
    hydrate_strict_cold_timer(
        timer_wait_workflow()
            .ok_or("wait workflow")
            .map_err(proptest::test_runner::TestCaseError::fail)?,
        RunId::new(84_042),
        StepIdx::new(1),
        PendingTimerKind::Wait,
        std::time::Duration::from_millis(10),
    )
    .map(|_| ())
}

#[test]
fn strict_fjall_cold_ask_keeps_its_original_deadline() -> proptest::test_runner::TestCaseResult {
    hydrate_strict_cold_timer(
        timer_ask_workflow()
            .ok_or("ask workflow")
            .map_err(proptest::test_runner::TestCaseError::fail)?,
        RunId::new(84_043),
        StepIdx::new(2),
        PendingTimerKind::Ask,
        std::time::Duration::from_millis(10),
    )
    .map(|_| ())
}
