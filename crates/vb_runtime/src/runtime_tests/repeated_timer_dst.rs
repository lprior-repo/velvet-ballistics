use proptest::prop_assert_eq;
use vb_core::workflow::{CompiledWorkflow, node};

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

// Each line is a shortest prefix followed by one edge of TimerAuthority.tla.
// Keep a FIFO of the accepted requests and compare its depth with the real
// command queue. Dispatch results and journal history expose out-of-order pops.
fn follow_timer_trace(at: Instant, trace: &str) -> TestCaseResult {
    let run = RunId::new(94);
    let journal = Arc::new(VolatileRuntimeJournal::new());
    let mut runtime = Runtime::new(NonZeroUsize::MIN, runtime_config(), journal.clone())?;
    runtime.submit_compiled(run, consecutive_waits()?)?;
    prop_assert_eq!(runtime.tick_all(), Ok(true));
    let mut tokens = std::collections::BTreeMap::new();
    let mut inbox = std::collections::VecDeque::new();
    let mut current = runtime.capture_timer_entry(run)?;
    prop_assert_eq!(current.generation, 1);
    prop_assert_eq!(current.deadline, at);
    tokens.insert(1, current);
    for edge in trace.split_whitespace() {
        let [op, rank @ b'1'..=b'2', sign, generation, b':', tail @ ..] = edge.as_bytes() else {
            return Err(TestCaseError::fail(format!("invalid TLC edge {edge}")));
        };
        let id = u64::from(rank.abs_diff(b'0'));
        let token = *tokens
            .get(&id)
            .ok_or_else(|| TestCaseError::fail("missing capture"))?;
        let before = journal.snapshot()?;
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
                prop_assert_eq!(current, token);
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
        let after = journal.snapshot()?;
        if *op == b'E' || *sign == b'-' {
            prop_assert_eq!(&after, &before, "trace {}, edge {}", trace, edge);
        }
        let queued = if tail == b"-" { &[] } else { tail };
        prop_assert_eq!(inbox.make_contiguous(), queued);
        prop_assert_eq!(runtime.shard_status(0)?.command_queue_depth, queued.len());
        let history = match generation {
            b'1' => vec![],
            b'2' => vec![(run, StepIdx::new(1))],
            b'0' => vec![(run, StepIdx::new(1)), (run, StepIdx::new(2))],
            _ => return Err(TestCaseError::fail("unexpected TLC generation")),
        };
        prop_assert_eq!(
            resolutions(&after),
            history,
            "trace {}, edge {}",
            trace,
            edge
        );
        prop_assert_eq!(
            runtime.counters_snapshot().runs_completed,
            u64::from(*generation == b'0')
        );
        if *generation == b'0' {
            prop_assert_eq!(
                runtime.capture_timer_entry(run),
                Err(RuntimeError::InvalidTimerFire)
            );
        } else {
            current = runtime.capture_timer_entry(run)?;
            prop_assert_eq!(current.generation, u64::from(generation.abs_diff(b'0')));
            prop_assert_eq!(
                (current.deadline, current.kind),
                (at, PendingTimerKind::Wait)
            );
            if let Some(previous) = tokens.insert(current.generation, current) {
                prop_assert_eq!(previous, current);
            }
        }
    }
    // Observe any queued suffix, including a stale head followed by a live
    // token. A queue-length comparison alone cannot detect reordered commands.
    for expected in inbox {
        let before = journal.snapshot()?;
        let next = match resolutions(&before).len() {
            0 => Some(b'1'),
            1 => Some(b'2'),
            _ => None,
        };
        if Some(expected) == next {
            prop_assert_eq!(runtime.tick_all(), Ok(true));
            let mut resolved = resolutions(&before);
            resolved.push((run, StepIdx::new(u16::from(expected.abs_diff(b'0')))));
            prop_assert_eq!(resolutions(&journal.snapshot()?), resolved);
        } else {
            prop_assert_eq!(runtime.tick_all(), Err(RuntimeError::InvalidTimerFire));
            prop_assert_eq!(journal.snapshot()?, before);
        }
    }
    prop_assert_eq!(runtime.shard_status(0)?.command_queue_depth, 0);
    Ok(())
}

#[test]
fn repeated_timer_dst_replays_every_tlc_edge() -> TestCaseResult {
    let traces = include_str!("../../tests/fixtures/timer_authority.txt");
    let at = Instant::now();
    let mut seen = std::collections::BTreeSet::new();
    for trace in traces.lines() {
        proptest::prop_assert!(!trace.is_empty() && seen.insert(trace));
        with_test_time(at, Some(1_000), || follow_timer_trace(at, trace))?;
    }
    prop_assert_eq!(seen.len(), 53);
    Ok(())
}
