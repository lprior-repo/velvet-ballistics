use crate::shard::helpers::timer::with_test_time;
use std::time::Instant;
use vb_storage::{FjallJournal, JournalEvent as Event};

type Check<T = ()> = Result<T, Box<dyn std::error::Error>>;
const ORIGIN: u64 = 1_000;

fn observe(runtime: &Runtime, events: &[Event], run: RunId) -> Check<String> {
    let mut journal = String::new();
    for (index, event) in events.iter().enumerate() {
        assert_eq!(event.seq().get(), u64::try_from(index)?);
        assert_eq!(event.run_id(), run);
        journal.push(match event {
            Event::RunAccepted { .. } => 'A',
            Event::RunAdmissionBudget { budget, .. } if budget.max_queue_depth == 1 => 'B',
            Event::CompatibilityDecisionEvent { decision, .. }
                if decision.boundary == vb_storage::compat::CompatBoundary::IrVersion
                    && decision.decision_code
                        == vb_storage::compat::CompatDecisionCode::AllowIdentical
                    && decision.old_schema_digest == decision.new_schema_digest
                    && decision.new_schema_digest
                        == vb_storage::compat::schema_version_digest(
                            vb_storage::compat::CURRENT_IR_VERSION,
                        )
                    && decision.authorize_live_effect().is_ok() =>
            {
                'C'
            }
            Event::RunBudgetOriginEvent {
                started_millis: ORIGIN,
                ..
            } => 'O',
            Event::StepStarted {
                step, attempt: 1, ..
            } => char::from_digit(u32::from(step.get()), 10)
                .ok_or("step outside activation model")?,
            Event::SlotWrittenEvent {
                slot: SlotIdx::ZERO,
                attempt: 1,
                ..
            } => 'W',
            Event::StepSucceeded {
                step: StepIdx::ZERO,
                output: SlotIdx::ZERO,
                ..
            } => 'P',
            Event::WaitScheduledEvent {
                step, attempt: 1, ..
            } if step.get() == 1 => 'U',
            other => return Err(format!("unexpected owned event {other:?}").into()),
        });
    }
    let boundary = runtime.pending_boundary_snapshot(8);
    let queue = boundary.command_queue_depth();
    let timers = boundary.pending_timer_count();
    let (active, cap) = match runtime.inspect_run_state(run) {
        Ok(state) => {
            assert_eq!(state.run_started_millis, Some(ORIGIN));
            let live = state.admission.as_ref().ok_or("missing admission")?;
            let [
                Event::RunAccepted { workflow, .. },
                Event::RunAdmissionBudget {
                    artifact_digest,
                    input_digest,
                    policy_pin,
                    granted_capabilities,
                    policy,
                    budget,
                    ..
                },
                Event::CompatibilityDecisionEvent { decision, .. },
                ..,
            ] = events
            else {
                return Err("missing owned admission prefix".into());
            };
            assert_eq!(state.workflow.digest(), *workflow);
            assert_eq!(live.run_id(), run);
            assert_eq!(live.artifact_digest(), *artifact_digest);
            assert_eq!(live.input_digest(), *input_digest);
            assert_eq!(live.policy_pin(), *policy_pin);
            assert_eq!(live.granted_capabilities(), granted_capabilities);
            assert_eq!(live.policy(), *policy);
            assert_eq!(live.ir_compat_decision(), Some(*decision));
            let live_budget = live.budget().ok_or("missing budget")?;
            assert_eq!(&live_budget, budget);
            (1, live_budget.max_queue_depth)
        }
        Err(RuntimeError::RunNotFound) => (0, 0),
        Err(error) => return Err(error.into()),
    };
    let shard = runtime.shard_for(run)?;
    let mut trace = String::new();
    for event in shard
        .trace_ring()
        .snapshot_for_run(run, shard.trace_ring().capacity())
    {
        trace.push(match event {
            TraceEvent::RunSubmitted { .. } => 'R',
            TraceEvent::StepStarted { step, .. } => char::from_digit(u32::from(step.get()), 10)
                .ok_or("step outside activation model")?,
            TraceEvent::SlotWritten {
                slot: SlotIdx::ZERO,
                value,
                ..
            } if postcard::from_bytes::<SlotValue>(&value)? == SlotValue::I64(61_000) => 'W',
            other => return Err(format!("unexpected owned trace {other:?}").into()),
        });
    }
    if trace.is_empty() {
        trace.push('-');
    }
    Ok(format!("{queue}|{active}|{journal}|{timers}|{cap}|{trace}"))
}

#[test]
fn owned_activation_replays_tlc_prefixes() -> Check {
    let now = Instant::now();
    let (dir, mut db, mut runtime, run, source) =
        with_test_time(now, Some(ORIGIN), review_owned_cap_runtime)
            .map_err(|error| error.to_string())?;
    let mut events = db.events_for_run_full(run)?;
    let workflow = with_test_time(now, Some(ORIGIN), || review_low_wait_workflow(1))?;
    assert_eq!(
        source,
        WorkflowDigest::from_bytes(blake3::hash(b"review owned queue cap").into())
    );
    assert_eq!(
        events.first(),
        Some(&Event::RunAccepted {
            run,
            seq: vb_storage::EventSeq::ZERO,
            workflow: workflow.digest()
        })
    );
    assert_eq!(observe(&runtime, &events, run)?, "0|0|ABCO|0|0|-");
    let mut rows = include_str!("../../tests/fixtures/owned_activation.txt").lines();
    for (index, operation) in [
        "UnknownSource",
        "NoClock",
        "Activate",
        "Duplicate",
        "Tick",
        "Activate",
        "Tick",
        "Restart",
        "Activate",
    ]
    .into_iter()
    .enumerate()
    {
        let result = match operation {
            "Tick" => {
                assert!(with_test_time(now, Some(ORIGIN), || runtime.tick_all())?);
                "Alive"
            }
            "Restart" => {
                drop(runtime);
                drop(db);
                db = Arc::new(FjallJournal::open(dir.path(), None)?);
                runtime = strict_runtime_for_owned_journal(db.clone())
                    .map_err(|error| error.to_string())?;
                "Restarted"
            }
            _ => {
                let digest = if operation == "UnknownSource" {
                    WorkflowDigest::from_bytes([9; 32])
                } else {
                    source
                };
                let clock = (operation != "NoClock").then_some(ORIGIN);
                match with_test_time(now, clock, || {
                    runtime.activate_owned_submission(run, digest)
                }) {
                    Ok(()) => "Queued",
                    Err(RuntimeError::RunNotFound) => "RunNotFound",
                    Err(RuntimeError::RecoveryCannotResume { reason })
                        if reason == "wall_clock_unavailable" =>
                    {
                        "WallClockUnavailable"
                    }
                    Err(RuntimeError::PerRunQueueDepthExceeded {
                        run: owner,
                        pending: 1,
                        limit: 1,
                    }) if owner == run => "QueueCap",
                    Err(RuntimeError::RunAlreadyExists) => "RunAlreadyExists",
                    Err(RuntimeError::StorageJournalAppend { source }) if matches!(source.as_ref(), vb_storage::JournalError::TooManyEvents {run: owner, limit: 5, observed: 6} if *owner == run) => {
                        "PrefixLimit"
                    }
                    other => return Err(format!("{operation}: {other:?}").into()),
                }
            }
        };
        let next = db.events_for_run_full(run)?;
        assert!(next.starts_with(&events));
        events = next;
        let state = observe(&runtime, &events, run)?;
        let actual = format!("{}|{operation}|{result}|{state}", index + 1);
        assert_eq!(rows.next(), Some(actual.as_str()));
    }
    assert_eq!(rows.next(), None);
    Ok(())
}
