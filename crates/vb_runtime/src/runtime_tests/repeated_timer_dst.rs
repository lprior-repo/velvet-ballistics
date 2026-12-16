use crate::journal::StorageRuntimeJournal;
use proptest::prop_assert_eq;
use vb_core::workflow::{CompiledWorkflow, node};
use vb_storage::{FjallJournal, JournalEvent};

fn consecutive_waits() -> Result<CompiledWorkflow, TestCaseError> {
    let wait = |step, next| {
        node(
            StepIdx::new(step),
            CompiledNodeKind::WaitUntil {
                deadline_slot: SlotIdx::ZERO,
            },
            None,
            Some(StepIdx::new(next)),
        )
    };
    Ok(CompiledWorkflow::try_from_parts(WorkflowParts {
        name: "consecutive_waits".into(),
        digest: WorkflowDigest::from_bytes([93; 32]),
        semantic_source_identity: None,
        source_metadata: None,
        nodes: Box::from([
            node(
                StepIdx::ZERO,
                CompiledNodeKind::SetConst {
                    value: ConstIdx::new(0),
                },
                Some(SlotIdx::ZERO),
                Some(StepIdx::new(1)),
            ),
            wait(1, 2),
            wait(2, 3),
            node(
                StepIdx::new(3),
                CompiledNodeKind::Finish {
                    result: SlotIdx::ZERO,
                },
                None,
                None,
            ),
        ]),
        constants: Box::from([ConstValue::I64(0)]),
        slot_count: 1,
        entry: StepIdx::ZERO,
        symbols_count: 0,
        expressions: Box::default(),
        accessors: Box::default(),
        resource_contract: ResourceContract::DEFAULT,
        input_slots: Box::default(),
        step_names: Box::default(),
    })?)
}

fn resolutions(events: &[RuntimeJournalEvent]) -> Vec<(RunId, StepIdx)> {
    events
        .iter()
        .filter_map(|event| match event {
            RuntimeJournalEvent::WaitResolved { run, step } => Some((*run, *step)),
            _ => None,
        })
        .collect()
}

fn replay_duplicate(at: Instant, queue_before_resolution: bool) -> TestCaseResult {
    let run = RunId::new(93);
    let journal = Arc::new(VolatileRuntimeJournal::new());
    let mut runtime = Runtime::new(NonZeroUsize::MIN, runtime_config(), journal.clone())?;
    runtime.submit_compiled(run, consecutive_waits()?)?;
    prop_assert_eq!(runtime.tick_all(), Ok(true));
    let first = runtime.capture_timer_entry(run)?;
    prop_assert_eq!(
        (first.run, first.kind, first.deadline),
        (run, PendingTimerKind::Wait, at)
    );
    runtime.timer_entry_fired(first)?;
    if queue_before_resolution {
        // Both deliveries pass the initial identity check. Dispatch must recheck.
        runtime.timer_entry_fired(first)?;
    }
    prop_assert_eq!(runtime.tick_all(), Ok(true));
    let second = runtime.capture_timer_entry(run)?;
    prop_assert_eq!(
        (second.run, second.kind, second.deadline),
        (run, PendingTimerKind::Wait, at)
    );
    let before = journal.snapshot()?;
    prop_assert_eq!(resolutions(&before), vec![(run, StepIdx::new(1))]);
    let stale = if queue_before_resolution {
        runtime.tick_all().map(|_| ())
    } else {
        runtime.timer_entry_fired(first)
    };
    prop_assert_eq!(
        stale,
        Err(RuntimeError::InvalidTimerFire),
        "duplicate first fire must not resolve the second wait, queued={}",
        queue_before_resolution
    );
    proptest::prop_assert_ne!(first.generation, second.generation);
    prop_assert_eq!(runtime.capture_timer_entry(run), Ok(second));
    prop_assert_eq!(runtime.counters_snapshot().runs_completed, 0);
    prop_assert_eq!(journal.snapshot()?, before);

    runtime.timer_entry_fired(second)?;
    prop_assert_eq!(runtime.tick_all(), Ok(true));
    prop_assert_eq!(runtime.counters_snapshot().runs_completed, 1);
    let completed = journal.snapshot()?;
    prop_assert_eq!(
        resolutions(&completed),
        vec![(run, StepIdx::new(1)), (run, StepIdx::new(2))]
    );
    prop_assert_eq!(
        runtime.timer_entry_fired(second),
        Err(RuntimeError::InvalidTimerFire)
    );
    prop_assert_eq!(runtime.tick_all(), Ok(true));
    prop_assert_eq!(journal.snapshot()?, completed);
    Ok(())
}

fn replay_after_cancel(at: Instant) -> TestCaseResult {
    let run = RunId::new(94);
    let journal = Arc::new(VolatileRuntimeJournal::new());
    let mut runtime = Runtime::new(NonZeroUsize::MIN, runtime_config(), journal.clone())?;
    runtime.submit_compiled(run, consecutive_waits()?)?;
    prop_assert_eq!(runtime.tick_all(), Ok(true));
    let retired = runtime.capture_timer_entry(run)?;
    prop_assert_eq!(
        (retired.run, retired.kind, retired.deadline),
        (run, PendingTimerKind::Wait, at)
    );

    // All three commands enter FIFO while the old timer is still current.
    // Only dispatch observes the cancellation and the new run's admission.
    runtime.cancel_run(run)?;
    runtime.submit_compiled(run, consecutive_waits()?)?;
    runtime.timer_entry_fired(retired)?;
    prop_assert_eq!(runtime.tick_all(), Ok(true));
    prop_assert_eq!(runtime.counters_snapshot().runs_failed, 1);
    prop_assert_eq!(runtime.tick_all(), Ok(true));
    let current = runtime.capture_timer_entry(run)?;
    prop_assert_eq!(
        (current.run, current.kind, current.deadline),
        (run, PendingTimerKind::Wait, at)
    );
    let before = journal.snapshot()?;
    proptest::prop_assert!(resolutions(&before).is_empty());
    prop_assert_eq!(
        runtime.timer_entry_fired(retired),
        Err(RuntimeError::InvalidTimerFire),
        "cancelled timer cannot be enqueued for the resubmitted run"
    );
    prop_assert_eq!(
        runtime.tick_all(),
        Err(RuntimeError::InvalidTimerFire),
        "queued cancelled timer cannot resolve the resubmitted run"
    );
    proptest::prop_assert_ne!(retired.generation, current.generation);
    prop_assert_eq!(runtime.capture_timer_entry(run), Ok(current));
    prop_assert_eq!(journal.snapshot()?, before);

    runtime.timer_entry_fired(current)?;
    prop_assert_eq!(runtime.tick_all(), Ok(true));
    prop_assert_eq!(
        resolutions(&journal.snapshot()?),
        vec![(run, StepIdx::new(1))]
    );
    let second = runtime.capture_timer_entry(run)?;
    runtime.timer_entry_fired(second)?;
    prop_assert_eq!(runtime.tick_all(), Ok(true));
    prop_assert_eq!(
        resolutions(&journal.snapshot()?),
        vec![(run, StepIdx::new(1)), (run, StepIdx::new(2))]
    );
    let counts = runtime.counters_snapshot();
    prop_assert_eq!(
        (
            counts.runs_submitted,
            counts.runs_failed,
            counts.runs_completed
        ),
        (2, 1, 1)
    );
    Ok(())
}

#[test]
fn repeated_timer_dst_rejects_duplicate_fire() -> TestCaseResult {
    let at = Instant::now();
    with_test_time(at, Some(1_000), || {
        replay_duplicate(at, false)?;
        replay_duplicate(at, true)?;
        replay_after_cancel(at)
    })
}

const TRACE_RUN: RunId = RunId::new(94);
type TraceResult<T> = Result<T, TestCaseError>;

// The model's ranks are stable capture identities. A volatile timer uses its
// rank as generation, while a durable timer uses the sequence of its schedule.
fn volatile_history(
    journal: &VolatileRuntimeJournal,
    rank: u8,
) -> TraceResult<(Vec<RuntimeJournalEvent>, Option<u64>)> {
    let events = journal.snapshot()?;
    let first = (TRACE_RUN, StepIdx::new(1));
    let second = (TRACE_RUN, StepIdx::new(2));
    let (history, generation) = match rank {
        b'1' => (vec![], Some(1)),
        b'2' => (vec![first], Some(2)),
        b'0' => (vec![first, second], None),
        _ => return Err(TestCaseError::fail("unexpected TLC rank")),
    };
    prop_assert_eq!(resolutions(&events), history);
    Ok((events, generation))
}

fn strict_history(db: &FjallJournal, rank: u8) -> TraceResult<(Vec<JournalEvent>, Option<u64>)> {
    #[derive(Debug, PartialEq)]
    enum Boundary {
        Scheduled(u16),
        Resolved(u16),
        Finished,
    }
    use Boundary::{Finished, Resolved, Scheduled};

    let events = db.events_for_run_full(TRACE_RUN)?;
    let mut history = Vec::new();
    for (index, row) in events.iter().enumerate() {
        prop_assert_eq!(row.run_id(), TRACE_RUN);
        prop_assert_eq!(row.seq().get(), u64::try_from(index)?);
        match row {
            JournalEvent::WaitScheduledEvent { step, attempt, .. } => {
                prop_assert_eq!(*attempt, 1);
                history.push(Scheduled(step.get()));
            }
            JournalEvent::WaitResolvedEvent { step, attempt, .. } => {
                prop_assert_eq!(*attempt, 1);
                history.push(Resolved(step.get()));
            }
            JournalEvent::RunFinished {
                result, attempt, ..
            } => {
                prop_assert_eq!((*result, *attempt), (SlotIdx::ZERO, 1));
                history.push(Finished);
            }
            _ => {}
        }
    }
    let expected = match rank {
        b'1' => vec![Scheduled(1)],
        b'2' => vec![Scheduled(1), Resolved(1), Scheduled(2)],
        b'0' => vec![
            Scheduled(1),
            Resolved(1),
            Scheduled(2),
            Resolved(2),
            Finished,
        ],
        _ => return Err(TestCaseError::fail("unexpected TLC rank")),
    };
    prop_assert_eq!(history, expected);
    let generation = match (rank, events.last()) {
        (b'0', Some(JournalEvent::RunFinished { .. })) => None,
        (_, Some(JournalEvent::WaitScheduledEvent { seq, .. })) => seq.get().checked_add(1),
        _ => return Err(TestCaseError::fail("unexpected durable tail")),
    };
    Ok((events, generation))
}

// Each line is a shortest prefix followed by one edge of TimerAuthority.tla.
// Keep a FIFO of accepted requests and compare its depth with the real queue.
// The same transitions and authority checks run against both journal types.
fn follow_timer_trace<E: PartialEq + std::fmt::Debug>(
    at: Instant,
    trace: &str,
    mut runtime: Runtime,
    observe: impl Fn(u8) -> TraceResult<(Vec<E>, Option<u64>)>,
) -> TraceResult<Vec<E>> {
    let run = TRACE_RUN;
    let mut tokens = std::collections::BTreeMap::new();
    let check = |runtime: &Runtime,
                 rank: u8,
                 captures: &mut std::collections::BTreeMap<u8, TimerEntry>|
     -> TraceResult<Vec<E>> {
        let (events, generation) = observe(rank)?;
        prop_assert_eq!(
            runtime.counters_snapshot().runs_completed,
            u64::from(rank == b'0')
        );
        if rank == b'0' {
            prop_assert_eq!(
                runtime.capture_timer_entry(run),
                Err(RuntimeError::InvalidTimerFire)
            );
        } else {
            let token = runtime.capture_timer_entry(run)?;
            prop_assert_eq!(
                Some(token.generation),
                generation,
                "trace {}, rank {}",
                trace,
                rank
            );
            prop_assert_eq!(
                (token.run, token.deadline, token.kind),
                (run, at, PendingTimerKind::Wait)
            );
            if let Some(previous) = captures.insert(rank, token) {
                prop_assert_eq!(previous, token);
            }
        }
        Ok(events)
    };
    prop_assert_eq!(runtime.tick_all(), Ok(true));
    let mut inbox = std::collections::VecDeque::new();
    let mut current = b'1';
    let mut before = check(&runtime, current, &mut tokens)?;
    for edge in trace.split_whitespace() {
        let [op, rank @ b'1'..=b'2', sign, next, b':', tail @ ..] = edge.as_bytes() else {
            return Err(TestCaseError::fail(format!("invalid TLC edge {edge}")));
        };
        let token = *tokens
            .get(rank)
            .ok_or_else(|| TestCaseError::fail("missing capture"))?;
        let result = match op {
            b'E' => {
                let result = runtime.timer_entry_fired(token);
                if result.is_ok() {
                    inbox.push_back(*rank);
                }
                result.map(|()| true)
            }
            b'D' => {
                prop_assert_eq!(inbox.pop_front(), Some(*rank));
                runtime.tick_all()
            }
            b'A' => {
                proptest::prop_assert!(inbox.is_empty());
                prop_assert_eq!(current, *rank);
                runtime.tick_all()
            }
            _ => return Err(TestCaseError::fail("unknown TLC operation")),
        };
        match sign {
            b'+' => prop_assert_eq!(result, Ok(true), "trace {}, edge {}", trace, edge),
            b'-' => prop_assert_eq!(
                result,
                Err(RuntimeError::InvalidTimerFire),
                "trace {}, edge {}",
                trace,
                edge
            ),
            _ => return Err(TestCaseError::fail("invalid TLC result")),
        }
        current = *next;
        let after = check(&runtime, current, &mut tokens)?;
        if *op == b'E' || *sign == b'-' {
            prop_assert_eq!(&after, &before, "trace {}, edge {}", trace, edge);
        } else {
            proptest::prop_assert!(after.starts_with(&before), "trace {}, edge {}", trace, edge);
        }
        before = after;
        let queued = if tail == b"-" { &[] } else { tail };
        prop_assert_eq!(inbox.make_contiguous(), queued);
        prop_assert_eq!(runtime.shard_status(0)?.command_queue_depth, queued.len());
    }
    // Observe any queued suffix, including a stale head followed by a live
    // token. A queue-length comparison alone cannot detect reordered commands.
    for expected in inbox {
        if expected == current {
            prop_assert_eq!(runtime.tick_all(), Ok(true));
            current = if current == b'1' { b'2' } else { b'0' };
            let after = check(&runtime, current, &mut tokens)?;
            proptest::prop_assert!(after.starts_with(&before));
            before = after;
        } else {
            prop_assert_eq!(runtime.tick_all(), Err(RuntimeError::InvalidTimerFire));
            prop_assert_eq!(&check(&runtime, current, &mut tokens)?, &before);
        }
    }
    prop_assert_eq!(runtime.shard_status(0)?.command_queue_depth, 0);
    Ok(before)
}

fn strict_workflow() -> TraceResult<CompiledWorkflow> {
    let mut parts = consecutive_waits()?.to_parts();
    parts.digest = WorkflowDigest::from_bytes([0; 32]);
    parts.digest = WorkflowDigest::from_bytes(blake3::hash(&postcard::to_allocvec(&parts)?).into());
    Ok(CompiledWorkflow::try_from_parts(parts)?)
}

fn strict_trace(at: Instant, trace: &str) -> TestCaseResult {
    let dir = tempfile::tempdir()?;
    let journal = Arc::new(FjallJournal::open(dir.path(), None)?);
    let runtime = Runtime::new(
        NonZeroUsize::MIN,
        ShardConfig {
            policy: RuntimePolicy::Strict,
            ..runtime_config()
        },
        StorageRuntimeJournal::shared_strict(Arc::clone(&journal)),
    )?;
    let workflow = strict_workflow()?;
    vb_storage::submit_artifact_with_contracts(&journal, &workflow, RuntimePolicy::Strict, &[])?;
    runtime.submit_direct_with_grants_and_contracts(
        TRACE_RUN,
        workflow,
        CapabilitySet::empty(),
        Box::default(),
    )?;
    let before = follow_timer_trace(at, trace, runtime, |rank| strict_history(&journal, rank))?;
    drop(journal);
    let reopened = FjallJournal::open(dir.path(), None)?;
    prop_assert_eq!(
        reopened.events_for_run_full(TRACE_RUN)?,
        before,
        "reopen trace {}",
        trace
    );
    Ok(())
}

#[test]
fn repeated_timer_dst_replays_every_tlc_edge() -> TestCaseResult {
    let traces = include_str!("../../tests/fixtures/timer_authority.txt");
    let at = Instant::now();
    let mut seen = std::collections::BTreeSet::new();
    for trace in traces.lines() {
        proptest::prop_assert!(!trace.is_empty() && seen.insert(trace));
        with_test_time(at, Some(1_000), || -> TestCaseResult {
            let journal = Arc::new(VolatileRuntimeJournal::new());
            let runtime = Runtime::new(NonZeroUsize::MIN, runtime_config(), journal.clone())?;
            runtime.submit_compiled(TRACE_RUN, consecutive_waits()?)?;
            follow_timer_trace(at, trace, runtime, |rank| volatile_history(&journal, rank))?;
            strict_trace(at, trace)
        })?;
    }
    prop_assert_eq!(seen.len(), 53);
    Ok(())
}

mod strict_timer_dst {
    include!("strict_timer_dst.rs");
}

mod strict_restart_matrix {
    include!("strict_restart_matrix.rs");
}

mod wait_sim_dst {
    include!("wait_sim_dst.rs");
}

mod commit_boundary_census {
    include!("commit_boundary_census.rs");
}
