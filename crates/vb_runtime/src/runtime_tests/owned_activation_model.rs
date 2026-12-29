use crate::journal::{RuntimeJournal, RuntimeJournalEvent as JournalEvent};
use crate::shard::helpers::timer::with_test_time;
use crate::{RuntimeError, RuntimeResult};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use vb_storage::{FjallJournal, JournalEvent as Event};

struct ActivationJournal {
    inner: crate::journal::SharedRuntimeJournal,
    run: vb_core::RunId,
    commits: Arc<Mutex<Vec<&'static str>>>,
}

fn activation_commit_code(events: &[JournalEvent]) -> RuntimeResult<&'static str> {
    let zero = StepIdx::ZERO;
    let slot = SlotIdx::ZERO;
    match events {
        [
            JournalEvent::StepStarted {
                step, attempt: 1, ..
            },
            JournalEvent::SlotWritten {
                slot: written,
                value,
                taint: Taint::Clean,
                extra: None,
                ..
            },
            JournalEvent::StepSucceeded {
                step: succeeded,
                output,
                attempt: 1,
                ..
            },
        ] if *step == zero
            && *written == slot
            && *succeeded == zero
            && *output == slot
            && postcard::from_bytes::<SlotValue>(value).ok() == Some(SlotValue::I64(61_000)) =>
        {
            Ok("0WP")
        }
        [
            JournalEvent::StepStarted {
                run,
                step,
                attempt: 1,
            },
            JournalEvent::SuspensionDeadline {
                run: timed_run,
                step: timed,
                deadline_unix_ms,
            },
            JournalEvent::WaitScheduled {
                run: scheduled,
                step: waiting,
            },
        ] if run == scheduled
            && (timed_run, timed) == (run, step)
            && *deadline_unix_ms == ORIGIN + 61_000
            && *step == StepIdx::new(1)
            && *waiting == StepIdx::new(1) =>
        {
            Ok("1U")
        }
        _ => Err(RuntimeError::UnsupportedOperation {
            operation: "unexpected_owned_activation_commit",
        }),
    }
}

impl RuntimeJournal for ActivationJournal {
    fn durability_profile(&self) -> Option<vb_storage::DurabilityProfile> {
        self.inner.durability_profile()
    }

    fn storage_journal(&self) -> Option<Arc<FjallJournal>> {
        self.inner.storage_journal()
    }

    fn probe(&self) -> RuntimeResult<()> {
        self.inner.probe()
    }

    fn append(&self, event: JournalEvent) -> RuntimeResult<()> {
        self.inner.append(event)
    }

    fn append_sequenced(
        &self,
        event: JournalEvent,
        seq: vb_storage::EventSeq,
    ) -> RuntimeResult<()> {
        self.inner.append_sequenced(event, seq)
    }

    fn convert_to_storage_event(
        &self,
        event: JournalEvent,
        seq: vb_storage::EventSeq,
    ) -> RuntimeResult<Event> {
        self.inner.convert_to_storage_event(event, seq)
    }

    fn append_sequenced_batch(
        &self,
        events: &[JournalEvent],
        seq: vb_storage::EventSeq,
    ) -> RuntimeResult<()> {
        if events.iter().any(|event| event.run_id() != self.run) {
            return Err(RuntimeError::UnsupportedOperation {
                operation: "owned_activation_commit_run_mismatch",
            });
        }
        let code = activation_commit_code(events)?;
        self.inner.append_sequenced_batch(events, seq)?;
        self.commits
            .lock()
            .map_err(|_| RuntimeError::JournalPoisoned)?
            .push(code);
        Ok(())
    }
}

fn owned_activation_runtime(
    journal: Arc<FjallJournal>,
    run: vb_core::RunId,
    commits: Arc<Mutex<Vec<&'static str>>>,
) -> RuntimeResult<Runtime> {
    let inner = crate::journal::StorageRuntimeJournal::shared_strict(journal);
    let observed = Arc::new(ActivationJournal {
        inner,
        run,
        commits,
    });
    Runtime::new(
        std::num::NonZeroUsize::MIN,
        ShardConfig {
            policy: vb_core::RuntimePolicy::Strict,
            step_budget_per_tick: 1,
            ..ShardConfig::default()
        },
        observed,
    )
}

type Check<T = ()> = Result<T, Box<dyn std::error::Error>>;
const ORIGIN: u64 = 1_000;

fn persisted_slot(events: &[Event]) -> Check<(String, String)> {
    for event in events {
        if let Event::SlotWrittenEvent {
            slot: SlotIdx::ZERO,
            value: Some(bytes),
            extra: Some(extra),
            attempt: 1,
            ..
        } = event
        {
            check_assert_eq!(event.slot_value()?, Some(SlotValue::I64(61_000)));
            let vb_storage::DecodedSlotWrittenExtra::Envelope(envelope) =
                vb_storage::decode_slot_written_extra(extra)
                    .map_err(|error| format!("slot taint decode: {error:?}"))?
            else {
                return Err("owned slot write lacks persisted taint envelope".into());
            };
            check_assert_eq!(envelope.taint, Taint::Clean);
            check_assert_eq!(envelope.frame_extra, None);
            check_assert_eq!(
                postcard::from_bytes::<SlotValue>(bytes)?,
                SlotValue::I64(61_000)
            );
            return Ok(("61000".to_owned(), "Clean".to_owned()));
        }
        if matches!(
            event,
            Event::SlotWrittenEvent {
                slot: SlotIdx::ZERO,
                attempt: 1,
                ..
            }
        ) {
            return Err("owned slot write lacks persisted value or taint".into());
        }
    }
    Ok(("-".to_owned(), "-".to_owned()))
}

fn observe(
    runtime: &Runtime,
    events: &[Event],
    run: RunId,
    now: Instant,
) -> Check<(String, usize, bool)> {
    let (slot_value, slot_taint) = persisted_slot(events)?;
    let mut journal = String::new();
    for (index, event) in events.iter().enumerate() {
        check_assert_eq!(event.seq().get(), u64::try_from(index)?);
        check_assert_eq!(event.run_id(), run);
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
            Event::SuspensionDeadlineEvent {
                step, attempt: 1, ..
            } if step.get() == 1 => continue,
            Event::WaitScheduledEvent {
                step, attempt: 1, ..
            } if step.get() == 1 => 'U',
            other => return Err(format!("unexpected owned event {other:?}").into()),
        });
    }
    let boundary = runtime.pending_boundary_snapshot(8);
    let queue = boundary.command_queue_depth();
    let timers = boundary.pending_timer_count();
    let wait_deadline = match runtime.shard_for(run)?.pending_timer_get(run) {
        None => {
            check_assert_eq!(timers, 0);
            0
        }
        Some(timer) => {
            check_assert_eq!(timers, 1);
            check_assert_eq!(timer.kind, crate::shard::PendingTimerKind::Wait);
            check_assert_eq!(timer.step, StepIdx::new(1));
            let Some(event @ Event::WaitScheduledEvent { .. }) = events.last() else {
                return Err("timer without durable wait".into());
            };
            let entry = runtime.capture_timer_entry(run)?;
            check_assert_eq!(entry.run, run);
            check_assert_eq!(entry.generation, event.seq().get() + 1);
            check_condition!(timer.matches_authority(entry.generation, entry.deadline, entry.kind));
            let state = runtime.inspect_run_state(run)?;
            check_assert_eq!(state.frame.pc(), timer.step);
            check_assert_eq!(
                state.frame.read_slot(SlotIdx::ZERO)?,
                &SlotValue::I64(61_000)
            );
            check_assert_eq!(state.frame.read_taint(SlotIdx::ZERO)?, Taint::Clean);
            check_assert_eq!(
                timer.deadline.checked_duration_since(now),
                Some(Duration::from_millis(61_000))
            );
            timer.deadline.duration_since(now).as_millis()
        }
    };
    let (active, cap) = match runtime.inspect_run_state(run) {
        Ok(state) => {
            check_assert_eq!(state.run_started_millis, Some(ORIGIN));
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
            check_assert_eq!(state.workflow.digest(), *workflow);
            check_assert_eq!(live.run_id(), run);
            check_assert_eq!(live.artifact_digest(), *artifact_digest);
            check_assert_eq!(live.input_digest(), *input_digest);
            check_assert_eq!(live.policy_pin(), *policy_pin);
            check_assert_eq!(live.granted_capabilities(), granted_capabilities);
            check_assert_eq!(live.policy(), *policy);
            check_assert_eq!(live.ir_compat_decision(), Some(*decision));
            let live_budget = live.budget().ok_or("missing budget")?;
            check_assert_eq!(&live_budget, budget);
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
    Ok((
        format!(
            "{queue}|{active}|{journal}|{timers}|{cap}|{trace}|{slot_value}|{slot_taint}|{wait_deadline}"
        ),
        queue,
        trace.contains('R'),
    ))
}

#[test]
fn owned_activation_replays_tlc_prefixes() -> Check {
    let mut rows = include_str!("../../tests/fixtures/owned_activation.txt").lines();
    replay_activation(true, &mut rows)?;
    replay_activation(false, &mut rows)?;
    check_assert_eq!(rows.next(), None);
    Ok(())
}

fn replay_activation(successor: bool, rows: &mut std::str::Lines<'_>) -> Check {
    let now = Instant::now();
    let mut workflow = with_test_time(now, Some(ORIGIN), || review_low_wait_workflow(1))?;
    if successor {
        let mut parts = workflow.to_parts();
        let mut nodes = parts.nodes.into_vec();
        nodes[1] = vb_core::workflow::node(
            StepIdx::new(1),
            vb_core::CompiledNodeKind::WaitUntil {
                deadline_slot: SlotIdx::ZERO,
            },
            None,
            Some(StepIdx::new(2)),
        );
        nodes.push(vb_core::workflow::node(
            StepIdx::new(2),
            vb_core::CompiledNodeKind::Finish {
                result: SlotIdx::ZERO,
            },
            None,
            None,
        ));
        parts.nodes = nodes.into_boxed_slice();
        parts.digest = WorkflowDigest::from_bytes([0; 32]);
        parts.digest =
            WorkflowDigest::from_bytes(blake3::hash(&postcard::to_allocvec(&parts)?).into());
        workflow = vb_core::CompiledWorkflow::try_from_parts(parts)?;
    }
    let (run, source, submission) =
        with_test_time(now, Some(ORIGIN), || review_owned_submission(&workflow))?;
    let dir = tempfile::tempdir()?;
    let mut db = Arc::new(FjallJournal::open(dir.path(), None)?);
    db.commit_run_submission(&submission, vb_core::RuntimePolicy::Strict)?;
    let commits = Arc::new(Mutex::new(Vec::new()));
    let mut runtime = with_test_time(now, Some(ORIGIN), || {
        owned_activation_runtime(db.clone(), run, Arc::clone(&commits))
    })?;
    let mut events = db.events_for_run_full(run)?;
    check_assert_eq!(
        source,
        WorkflowDigest::from_bytes(blake3::hash(b"review owned queue cap").into())
    );
    check_assert_eq!(
        events.first(),
        Some(&Event::RunAccepted {
            run,
            seq: vb_storage::EventSeq::ZERO,
            workflow: workflow.digest()
        })
    );
    let (initial, mut previous_queue, mut previous_submitted) =
        observe(&runtime, &events, run, now)?;
    check_assert_eq!(initial, "0|0|ABCO|0|0|-|-|-|0");
    let route = if successor { "Finish" } else { "NoNext" };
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
        "RecoverProduct",
        "RecoverAndResume",
        "Tick",
    ]
    .into_iter()
    .enumerate()
    {
        let commits_before = commits
            .lock()
            .map_err(|_| "commit observer poisoned")?
            .len();
        let result = match operation {
            "Tick" => {
                check_condition!(with_test_time(now, Some(ORIGIN), || runtime.tick_all())?);
                let observed = commits.lock().map_err(|_| "commit observer poisoned")?;
                match observed.len().checked_sub(commits_before) {
                    Some(1) => "Alive",
                    Some(0) => "IdleAlive",
                    _ => return Err("multiple activation commits in one tick".into()),
                }
            }
            "RecoverProduct" => {
                let product = with_test_time(now, Some(ORIGIN), || runtime.recover_product(run))?;
                let summary = product.summary();
                check_assert_eq!(summary.run, run);
                check_assert_eq!(summary.workflow, Some(workflow.digest()));
                check_assert_eq!((summary.steps_started, summary.steps_succeeded), (2, 1));
                check_assert_eq!((summary.suspensions, summary.slots_written), (1, 1));
                match product {
                    crate::recovery::RuntimeRecoveryProduct::Resumable(product) => {
                        check_assert_eq!(
                            product.boundary_kind(),
                            crate::recovery::RecoveredRunBoundaryKind::WaitingTimer
                        );
                        "Resumable"
                    }
                    crate::recovery::RuntimeRecoveryProduct::CannotResume(product) => {
                        let mut blocked =
                            vb_storage::recovery::RecoveryCannotResumeState::RESUMABLE;
                        blocked.pending_timers = true;
                        check_assert_eq!(product.state(), blocked);
                        check_assert_eq!(product.reason(), "pending_timers");
                        "PendingTimers"
                    }
                    other => return Err(format!("unexpected product {other:?}").into()),
                }
            }
            "RecoverAndResume" => {
                match with_test_time(now, Some(ORIGIN), || runtime.recover_and_resume(run)) {
                    Ok(()) => "Resumed",
                    Err(RuntimeError::RecoveryCannotResume { reason })
                        if reason == "pending_timers" =>
                    {
                        "PendingTimers"
                    }
                    other => return Err(format!("unexpected resume {other:?}").into()),
                }
            }
            "Restart" => {
                drop(runtime);
                crate::runtime::power::lose(dir.path(), db)?;
                db = Arc::new(FjallJournal::open(dir.path(), None)?);
                runtime = with_test_time(now, Some(ORIGIN), || {
                    owned_activation_runtime(db.clone(), run, Arc::clone(&commits))
                })?;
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
        let committed = {
            let observed = commits.lock().map_err(|_| "commit observer poisoned")?;
            match observed.len().checked_sub(commits_before) {
                Some(0) => "-",
                Some(1) => observed[commits_before],
                _ => return Err("multiple activation commits in one operation".into()),
            }
        };
        let next = db.events_for_run_full(run)?;
        check_condition!(next.starts_with(&events));
        if index >= 9 {
            check_assert_eq!(committed, "-", "recovery operation committed effects");
            check_assert_eq!(next, events, "recovery operation appended durable events");
        }
        events = next;
        let (state, queue, submitted) = observe(&runtime, &events, run, now)?;
        let queued = if queue > previous_queue { "Q" } else { "-" };
        let activated = if submitted && !previous_submitted {
            "A"
        } else {
            "-"
        };
        previous_queue = queue;
        previous_submitted = submitted;
        let actual = format!(
            "{route}|{:02}|{operation}|{result}|{state}|{queued}|{activated}|{committed}",
            index + 1
        );
        check_assert_eq!(rows.next(), Some(actual.as_str()), "operation {operation}");
    }
    Ok(())
}
