// Child of repeated_timer_dst. Census of every legal strict commit boundary of
// workflow shapes on a real Fjall journal.
//
// Shapes A to F and repeat (E) are the first round. Shapes G to L are plans
// that scalar replay refuses (see the eligibility conditions in
// vb_storage/src/recovery/complete_scalar.rs); they live in the child file
// commit_boundary_census_extra.rs together with the retry diagnostics.
//
// A boundary is a durable length recorded by CountingJournal on the reference
// run. Recovery at boundary b seeds H[..b] into a fresh Fjall directory. The
// same driver then delivers whichever stimulus is pending, so reference and
// recovered runs see identical stimulus values.
use super::strict_restart_matrix::{
    CountingJournal, Observation, label, strict_runtime, violations,
};
use super::*;
use crate::RuntimeResult;
use crate::journal::SharedRuntimeJournal;
use proptest::{prop_assert, prop_assert_eq};
use std::path::Path;
use vb_core::workflow::node;
use vb_storage::recovery::recover_runtime_frame_seed_from_events_with_workflow;
use vb_storage::{FjallJournal, JournalEvent, RunInputsRecord};

const SHAPES: [Shape; 12] = [
    Shape::Ask,
    Shape::Action,
    Shape::Wait,
    Shape::Retry,
    Shape::Pure,
    Shape::Repeat,
    Shape::InputAction,
    Shape::InputAsk,
    Shape::InputWait,
    Shape::HandlerAction,
    Shape::AskDeadline,
    Shape::HandlerAsk,
];
const MAX_ROUNDS: usize = 16;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Shape {
    // Round one.
    Ask,
    Action,
    Wait,
    Retry,
    Pure,
    Repeat,
    // Retained inputs, action handlers and deadlines exercise both recovery paths.
    InputAction,
    InputAsk,
    InputWait,
    HandlerAction,
    AskDeadline,
    // An unused handler, followed by an ask. Replay must preserve both values.
    HandlerAsk,
    // The same continuation after a delayed action retry, on the summary path.
    RetryAsk,
}

impl Shape {
    fn name(self) -> &'static str {
        match self {
            Self::Ask => "ask",
            Self::Action => "action",
            Self::Wait => "wait_action",
            Self::Retry => "retry",
            Self::Pure => "pure",
            Self::Repeat => "repeat",
            Self::InputAction => "input_action",
            Self::InputAsk => "input_ask",
            Self::InputWait => "input_wait",
            Self::HandlerAction => "handler_action",
            Self::AskDeadline => "ask_deadline",
            Self::HandlerAsk => "handler_action_ask",
            Self::RetryAsk => "retry_action_ask",
        }
    }

    // Shapes whose submission binds one declared input slot to 42.
    fn has_input(self) -> bool {
        matches!(self, Self::InputAction | Self::InputAsk | Self::InputWait)
    }

    fn has_ask(self) -> bool {
        matches!(
            self,
            Self::Ask | Self::InputAsk | Self::AskDeadline | Self::HandlerAsk | Self::RetryAsk
        )
    }

    fn ask_step(self) -> StepIdx {
        match self {
            Self::InputAsk => StepIdx::ZERO,
            Self::AskDeadline | Self::HandlerAsk | Self::RetryAsk => StepIdx::new(2),
            _ => StepIdx::new(1),
        }
    }

    // The step whose action ticket the driver completes or fails.
    fn action_step(self) -> Option<StepIdx> {
        match self {
            Self::InputAction => Some(StepIdx::ZERO),
            Self::Action
            | Self::Retry
            | Self::HandlerAction
            | Self::HandlerAsk
            | Self::RetryAsk => Some(StepIdx::new(1)),
            Self::Wait => Some(StepIdx::new(2)),
            Self::Ask
            | Self::Pure
            | Self::Repeat
            | Self::InputAsk
            | Self::InputWait
            | Self::AskDeadline => None,
        }
    }

    fn contracts(self) -> Vec<ActionContract> {
        match self {
            Self::Action
            | Self::Wait
            | Self::Retry
            | Self::RetryAsk
            | Self::InputAction
            | Self::HandlerAction
            | Self::HandlerAsk => {
                vec![ActionContract {
                    required_capabilities: Box::default(),
                    ..action_contract(ActionId::new(0), 1, 1)
                }]
            }
            Self::Ask
            | Self::Pure
            | Self::Repeat
            | Self::InputAsk
            | Self::InputWait
            | Self::AskDeadline => Vec::new(),
        }
    }

    fn retries_action(self) -> bool {
        matches!(self, Self::Retry | Self::RetryAsk)
    }

    fn workflow(self) -> TraceResult<CompiledWorkflow> {
        let set_zero = |step: u16, next: u16| {
            node(
                StepIdx::new(step),
                CompiledNodeKind::SetConst {
                    value: ConstIdx::new(0),
                },
                Some(SlotIdx::ZERO),
                Some(StepIdx::new(next)),
            )
        };
        let do_node = |step: u16, next: u16| {
            node(
                StepIdx::new(step),
                CompiledNodeKind::Do {
                    action: ActionId::new(0),
                    input: SlotIdx::ZERO,
                },
                Some(SlotIdx::new(1)),
                Some(StepIdx::new(next)),
            )
        };
        let finish = |step: u16, slot: u16| {
            node(
                StepIdx::new(step),
                CompiledNodeKind::Finish {
                    result: SlotIdx::new(slot),
                },
                None,
                None,
            )
        };
        let (nodes, slot_count) = match self {
            Self::Ask => (
                vec![
                    set_zero(0, 1),
                    node(
                        StepIdx::new(1),
                        CompiledNodeKind::Ask {
                            prompt: SlotIdx::ZERO,
                            timeout_slot: Option::<SlotIdx>::None.into(),
                        },
                        Some(SlotIdx::new(2)),
                        Some(StepIdx::new(2)),
                    ),
                    node(
                        StepIdx::new(2),
                        CompiledNodeKind::AskResume {
                            answer: SlotIdx::new(2),
                        },
                        None,
                        Some(StepIdx::new(3)),
                    ),
                    finish(3, 2),
                ],
                3,
            ),
            Self::Action => (vec![set_zero(0, 1), do_node(1, 2), finish(2, 1)], 2),
            Self::Wait => (
                vec![
                    set_zero(0, 1),
                    node(
                        StepIdx::new(1),
                        CompiledNodeKind::WaitUntil {
                            deadline_slot: SlotIdx::ZERO,
                        },
                        None,
                        Some(StepIdx::new(2)),
                    ),
                    do_node(2, 3),
                    finish(3, 1),
                ],
                2,
            ),
            Self::Retry => {
                let mut retried = do_node(1, 2);
                retried.retry = Some(vb_core::workflow::CompiledRetryPolicy {
                    max_attempts: 3,
                    delay_ms: 100,
                });
                (vec![set_zero(0, 1), retried, finish(2, 1)], 2)
            }
            Self::Pure => (
                vec![
                    set_zero(0, 1),
                    node(
                        StepIdx::new(1),
                        CompiledNodeKind::Copy {
                            source: SlotIdx::ZERO,
                        },
                        Some(SlotIdx::new(1)),
                        Some(StepIdx::new(2)),
                    ),
                    finish(2, 1),
                ],
                2,
            ),
            // RepeatStart (attempt slot 1, body 2, done 4), a pure Nop body,
            // RepeatCheck with the back-edge to the body, then Finish.
            Self::Repeat => (
                vec![
                    set_zero(0, 1),
                    node(
                        StepIdx::new(1),
                        CompiledNodeKind::RepeatStart {
                            max_attempts: 2.into(),
                            body: StepIdx::new(2),
                            done: StepIdx::new(4),
                        },
                        Some(SlotIdx::new(1)),
                        None,
                    ),
                    node(
                        StepIdx::new(2),
                        CompiledNodeKind::Nop,
                        None,
                        Some(StepIdx::new(3)),
                    ),
                    node(
                        StepIdx::new(3),
                        CompiledNodeKind::RepeatCheck {
                            attempt_slot: SlotIdx::new(1),
                            done: StepIdx::new(4),
                        },
                        Some(SlotIdx::new(1)),
                        Some(StepIdx::new(2)),
                    ),
                    finish(4, 0),
                ],
                2,
            ),
            Self::InputAction
            | Self::InputAsk
            | Self::InputWait
            | Self::HandlerAction
            | Self::AskDeadline
            | Self::HandlerAsk
            | Self::RetryAsk => return extra::workflow(self),
        };
        let mut parts = WorkflowParts {
            semantic_source_identity: None,
            source_metadata: None,
            name: self.name().into(),
            digest: WorkflowDigest::from_bytes([0; 32]),
            nodes: Box::from(nodes),
            expressions: Box::from([]),
            accessors: Box::from([]),
            constants: Box::from([ConstValue::I64(0)]),
            slot_count,
            symbols_count: 0,
            entry: StepIdx::ZERO,
            step_names: Box::from([]),
            resource_contract: ResourceContract::DEFAULT,
            input_slots: Box::from([]),
        };
        parts.digest =
            WorkflowDigest::from_bytes(blake3::hash(&postcard::to_allocvec(&parts)?).into());
        Ok(CompiledWorkflow::try_from_parts(parts)?)
    }
}

fn answer_value() -> SlotValue {
    SlotValue::I64(7)
}

// The value bound to the declared input slot of the input shapes.
fn input_value() -> SlotValue {
    SlotValue::I64(42)
}

// What the action completes with.
fn output_value(_shape: Shape) -> SlotValue {
    SlotValue::I64(99)
}

// Stimuli the driver delivers. Fire: a pending timer. Advance: a pending retry
// timer, delivered by moving the clock to its deadline. Answer: a pending ask.
// Complete and Fail: a pending action ticket (Fail only on the first attempt
// of the retry shape).
#[derive(Clone)]
enum Delivery {
    Fire(TimerEntry),
    Advance(TimerEntry),
    Answer(crate::shard::AskTicket),
    Complete(ActionTicket),
    Fail(ActionTicket),
}

impl Delivery {
    fn label(&self) -> &'static str {
        match self {
            Self::Fire(_) => "fire",
            Self::Advance(_) => "advance",
            Self::Answer(_) => "answer",
            Self::Complete(_) => "complete",
            Self::Fail(_) => "fail",
        }
    }
}

fn next_delivery(runtime: &Runtime, shape: Shape) -> Option<Delivery> {
    // An ask is answered before its deadline timer fires.
    if shape.has_ask()
        && let Some(ticket) = runtime.lookup_pending_ask_ticket(TRACE_RUN, shape.ask_step())
    {
        return Some(Delivery::Answer(ticket));
    }
    if let Ok(entry) = runtime.capture_timer_entry(TRACE_RUN) {
        return Some(if shape.retries_action() {
            Delivery::Advance(entry)
        } else {
            Delivery::Fire(entry)
        });
    }
    let step = shape.action_step()?;
    let ticket = runtime.lookup_pending_action_ticket(TRACE_RUN, u64::from(step.get()))?;
    if shape.retries_action() && ticket.attempt == 1 {
        Some(Delivery::Fail(ticket))
    } else {
        Some(Delivery::Complete(ticket))
    }
}

fn deliver(runtime: &mut Runtime, delivery: Delivery, shape: Shape) -> Result<(), String> {
    let label = delivery.label();
    let outcome = match delivery {
        Delivery::Fire(entry) => runtime.timer_entry_fired(entry),
        Delivery::Advance(entry) => {
            with_test_time(entry.deadline, Some(1_000), || runtime.tick_all()).map(|_| ())
        }
        Delivery::Answer(ticket) => runtime.answer_ask(AskAnswer {
            ticket,
            answer_slot: SlotIdx::new(2),
            value: answer_value(),
            taint: Taint::Clean,
            encoded_len: encoded_len(&answer_value()),
        }),
        Delivery::Complete(ticket) => {
            let value = output_value(shape);
            let len = encoded_len(&value);
            runtime.complete_action_with_output(
                ticket,
                vb_core::action::ActionOutputReady {
                    output_slot: SlotIdx::new(1),
                    value,
                    taint: Taint::Clean,
                    encoded_len: len,
                },
            )
        }
        Delivery::Fail(ticket) => runtime.fail_action(ticket, ActionFailureCode::Timeout.into()),
    };
    outcome.map_err(|error| format!("deliver {label}: {error:?}"))
}

fn durable_len(db: &FjallJournal) -> Result<usize, String> {
    db.events_for_run_full(TRACE_RUN)
        .map(|rows| rows.len())
        .map_err(|error| format!("read: {error:?}"))
}

// Ticks, then delivers one pending stimulus, until the run completes. Returns
// the stimuli delivered with the durable length at each delivery. Any error
// is returned as text so that callers can report it as a finding.
fn drive(
    runtime: &mut Runtime,
    db: &FjallJournal,
    shape: Shape,
) -> Result<Vec<(&'static str, usize)>, String> {
    drive_with(runtime, db, shape, &mut |_, _| {})
}

// As drive, and calls `on_tick` with the runtime and the durable length after
// each tick.
fn drive_with(
    runtime: &mut Runtime,
    db: &FjallJournal,
    shape: Shape,
    on_tick: &mut dyn FnMut(&Runtime, usize),
) -> Result<Vec<(&'static str, usize)>, String> {
    let mut log = Vec::new();
    for _ in 0..MAX_ROUNDS {
        if runtime.counters_snapshot().runs_completed >= 1 {
            return Ok(log);
        }
        let before = durable_len(db)?;
        runtime
            .tick_all()
            .map_err(|error| format!("tick: {error:?}"))?;
        on_tick(runtime, durable_len(db)?);
        let counts = runtime.counters_snapshot();
        if counts.runs_failed >= 1 {
            return Err(format!("run failed after {} stimuli", log.len()));
        }
        if counts.runs_completed >= 1 {
            return Ok(log);
        }
        match next_delivery(runtime, shape) {
            Some(delivery) => {
                log.push((delivery.label(), durable_len(db)?));
                deliver(runtime, delivery, shape)?;
            }
            // A loop may need several ticks with nothing to deliver. Only a
            // tick that leaves the durable history unchanged is a stall.
            None if durable_len(db)? == before => {
                return Err(format!(
                    "stalled with no pending stimulus after {} stimuli",
                    log.len()
                ));
            }
            None => {}
        }
    }
    Err(format!("no completion within {MAX_ROUNDS} rounds"))
}

// The fields compared between histories: kind, step, attempt, slot, and the
// decoded value when a slot is written. Sequence numbers and timer detail are
// left out, so only the workflow-level meaning of each row is compared.
#[derive(Debug, PartialEq, Eq)]
struct Proj {
    kind: String,
    step: Option<String>,
    attempt: Option<String>,
    slot: Option<String>,
    value: Option<String>,
}

fn decode(bytes: &[u8]) -> String {
    match postcard::from_bytes::<SlotValue>(bytes) {
        Ok(value) => format!("{value:?}"),
        Err(_) => format!("raw{bytes:?}"),
    }
}

fn project(row: &JournalEvent) -> Proj {
    let kind: String = format!("{row:?}")
        .chars()
        .take_while(char::is_ascii_alphanumeric)
        .collect();
    let mut proj = Proj {
        kind,
        step: None,
        attempt: None,
        slot: None,
        value: None,
    };
    match row {
        JournalEvent::StepStarted { step, attempt, .. }
        | JournalEvent::StepFailed { step, attempt, .. }
        | JournalEvent::ActionScheduled { step, attempt, .. }
        | JournalEvent::ActionCompletedEvent { step, attempt, .. }
        | JournalEvent::ActionFailedEvent { step, attempt, .. }
        | JournalEvent::WaitScheduledEvent { step, attempt, .. }
        | JournalEvent::WaitResolvedEvent { step, attempt, .. }
        | JournalEvent::AskScheduledEvent { step, attempt, .. }
        | JournalEvent::AskAnsweredEvent { step, attempt, .. }
        | JournalEvent::RetryScheduledEvent { step, attempt, .. }
        | JournalEvent::AskTimedOutEvent { step, attempt, .. }
        | JournalEvent::RetryTimerScheduled { step, attempt, .. }
        | JournalEvent::RetryCheckpoint { step, attempt, .. } => {
            proj.step = Some(format!("{step:?}"));
            proj.attempt = Some(format!("{attempt:?}"));
        }
        JournalEvent::StepSucceeded { step, output, .. } => {
            proj.step = Some(format!("{step:?}"));
            proj.slot = Some(format!("{output:?}"));
        }
        JournalEvent::SlotWrittenEvent {
            slot,
            value,
            attempt,
            ..
        } => {
            proj.slot = Some(format!("{slot:?}"));
            proj.attempt = Some(format!("{attempt:?}"));
            proj.value = value.as_deref().map(decode);
        }
        JournalEvent::RunFinished {
            result, attempt, ..
        } => {
            proj.slot = Some(format!("{result:?}"));
            proj.attempt = Some(format!("{attempt:?}"));
        }
        JournalEvent::RunFailedEvent { attempt, .. } => {
            proj.attempt = Some(format!("{attempt:?}"));
        }
        JournalEvent::ActionScheduledTicket { ticket, output, .. } => {
            proj.step = Some(format!("{:?}", ticket.step));
            proj.attempt = Some(format!("{:?}", ticket.attempt));
            proj.slot = Some(format!("{output:?}"));
        }
        JournalEvent::ActionCompletedEnvelope {
            ticket,
            output,
            value,
            ..
        } => {
            proj.step = Some(format!("{:?}", ticket.step));
            proj.attempt = Some(format!("{:?}", ticket.attempt));
            proj.slot = Some(format!("{output:?}"));
            proj.value = Some(decode(value));
        }
        _ => {}
    }
    proj
}

fn project_all(rows: &[JournalEvent]) -> Vec<Proj> {
    rows.iter().map(project).collect()
}

// None when the projected histories agree, else a description of the first
// row that differs (or of the length mismatch).
fn first_difference(got: &[JournalEvent], want: &[JournalEvent]) -> Option<String> {
    let (projected, expected) = (project_all(got), project_all(want));
    if projected == expected {
        return None;
    }
    let index = projected
        .iter()
        .zip(expected.iter())
        .position(|(a, b)| a != b)
        .unwrap_or_else(|| projected.len().min(expected.len()));
    Some(format!(
        "first difference at row {index}: got {:?} want {:?} (lengths {} vs {})",
        projected.get(index),
        expected.get(index),
        projected.len(),
        expected.len()
    ))
}

fn labels_of(rows: &[JournalEvent]) -> String {
    rows.iter().map(label).collect::<Vec<_>>().join(",")
}

// Attempts and fencing tokens of the action and retry rows, in row order.
// Used to read a crash-chain history without printing whole rows.
fn fencing_summary(rows: &[JournalEvent]) -> String {
    rows.iter()
        .filter_map(|row| match row {
            JournalEvent::ActionScheduledTicket { ticket, .. } => Some(format!(
                "sched(att={},fence={})",
                ticket.attempt, ticket.fencing_token
            )),
            JournalEvent::RetryTimerScheduled { timer, .. } => Some(format!(
                "retry(gen={},failed_fence={},next={})",
                timer.generation, timer.failed_ticket.fencing_token, timer.next_attempt
            )),
            _ => None,
        })
        .collect::<Vec<_>>()
        .join(" ")
}

// violations() takes only StepSucceeded and WaitResolvedEvent as evidence that
// the pc may be ahead of the prefix. Action completions and answered asks are
// durable evidence too, so its pc breach is dropped and recomputed here with
// that wider evidence set. Its start count is per step, and a retried step
// legitimately starts once per attempt, so that breach is dropped for the
// retry shape; the reference comparison still catches any extra start there.
// A loop body runs once per iteration, so the repeat shape drops the
// re-execution breaches for the same reason.
fn evidence_breaches(
    shape: Shape,
    rows: &[JournalEvent],
    obs: &Observation,
    workflow: &CompiledWorkflow,
) -> TraceResult<Vec<String>> {
    let mut breaches: Vec<String> = violations(rows, obs, workflow)?
        .into_iter()
        .filter(|breach| {
            let loop_body = shape == Shape::Repeat
                && (breach.starts_with("re-executed") || breach.starts_with("second write"));
            !breach.starts_with("storage pc ")
                && !(shape.retries_action() && breach.ends_with("(charged twice)"))
                && !loop_body
                && !(shape == Shape::Repeat && breach.ends_with("(charged twice)"))
        })
        .collect();
    if obs.unreadable.is_some() {
        return Ok(breaches);
    }
    let bound = rows
        .iter()
        .filter_map(|row| match row {
            JournalEvent::StepSucceeded { step, .. }
            | JournalEvent::WaitResolvedEvent { step, .. }
            | JournalEvent::ActionCompletedEvent { step, .. }
            | JournalEvent::AskAnsweredEvent { step, .. } => Some(step.get().saturating_add(1)),
            JournalEvent::ActionCompletedEnvelope { ticket, .. } => {
                Some(ticket.step.get().saturating_add(1))
            }
            _ => None,
        })
        .max()
        .unwrap_or(0);
    if let Ok(seed) = recover_runtime_frame_seed_from_events_with_workflow(rows, workflow)
        && seed.seed().pc.get() > bound
    {
        breaches.push(format!(
            "storage pc {:?} is ahead of evidence bound {bound}",
            seed.seed().pc
        ));
    }
    Ok(breaches)
}

fn submit(db: &Arc<FjallJournal>, runtime: &mut Runtime, shape: Shape) -> TraceResult<()> {
    let workflow = shape.workflow()?;
    let contracts = shape.contracts();
    vb_storage::submit_artifact_with_contracts(db, &workflow, RuntimePolicy::Strict, &contracts)?;
    if shape.has_input() {
        runtime.submit_direct_with_inputs_grants_and_contracts(
            TRACE_RUN,
            workflow,
            Box::from([(SlotIdx::ZERO, input_value())]),
            CapabilitySet::empty(),
            contracts.into_boxed_slice(),
        )?;
    } else {
        runtime.submit_direct_with_grants_and_contracts(
            TRACE_RUN,
            workflow,
            CapabilitySet::empty(),
            contracts.into_boxed_slice(),
        )?;
    }
    Ok(())
}

// Seeds a fresh journal with exactly `rows`. The admission batch goes through
// the admission path, which needs the run inputs record. The artifact carries
// the shape's contracts.
fn seed(
    path: &Path,
    workflow: &CompiledWorkflow,
    contracts: &[ActionContract],
    inputs: &RunInputsRecord,
    admission: &[JournalEvent],
    rows: &[JournalEvent],
) -> TraceResult<Arc<FjallJournal>> {
    let db = Arc::new(FjallJournal::open(path, None)?);
    vb_storage::submit_artifact_with_contracts(&db, workflow, RuntimePolicy::Strict, contracts)?;
    if rows.get(..admission.len()) == Some(admission) {
        db.append_runtime_admission_batch(
            admission,
            inputs,
            vb_storage::DurabilityProfile::Strict,
        )?;
        if let Some(rest) = rows.get(admission.len()..)
            && !rest.is_empty()
        {
            db.append_strict_batch(rest)?;
        }
    } else if !rows.is_empty() {
        db.append_strict_batch(rows)?;
    }
    Ok(db)
}

struct Reference {
    rows: Vec<JournalEvent>,
    inputs: RunInputsRecord,
    // Durable lengths after each commit, in order. The first is the admission.
    boundaries: Vec<usize>,
    stimuli: Vec<(&'static str, usize)>,
}

impl Reference {
    fn admission_len(&self) -> usize {
        self.boundaries.first().copied().unwrap_or(0)
    }
}

fn reference_run(shape: Shape) -> TraceResult<Reference> {
    let dir = tempfile::tempdir()?;
    let db = Arc::new(FjallJournal::open(dir.path(), None)?);
    let journal = Arc::new(CountingJournal {
        inner: StorageRuntimeJournal::strict(db.clone()),
        db: db.clone(),
        log: std::sync::Mutex::new(Vec::new()),
    });
    let mut runtime = strict_runtime(journal.clone())?;
    submit(&db, &mut runtime, shape)?;
    let stimuli = drive(&mut runtime, &db, shape).map_err(TestCaseError::fail)?;
    let rows = db.events_for_run_full(TRACE_RUN)?;
    let inputs = db
        .run_inputs(TRACE_RUN)?
        .ok_or_else(|| TestCaseError::fail("reference run has no inputs record"))?;
    let boundaries = journal
        .log
        .lock()
        .map_err(|_| TestCaseError::fail("journal log poisoned"))?
        .iter()
        .map(|(_, length)| *length)
        .collect();
    Ok(Reference {
        rows,
        inputs,
        boundaries,
        stimuli,
    })
}

// The legal boundaries that a crash can land on, below the complete history.
fn crash_boundaries(reference: &Reference) -> Vec<usize> {
    let length = reference.rows.len();
    reference
        .boundaries
        .iter()
        .copied()
        .filter(|boundary| *boundary < length)
        .collect()
}

// One cold restart at a boundary, before any comparison.
struct Recovery {
    product: String,
    resume: String,
    driven: Result<Vec<(&'static str, usize)>, String>,
    combined: Vec<JournalEvent>,
}

// Seeds H[..length], classifies the product, resumes, and drives to completion
// (or to failure) with the same stimuli as the reference.
fn recover_from(reference: &Reference, shape: Shape, length: usize) -> TraceResult<Recovery> {
    let prefix = reference
        .rows
        .get(..length)
        .ok_or_else(|| TestCaseError::fail("boundary out of range"))?;
    let admission = reference
        .rows
        .get(..reference.admission_len())
        .ok_or_else(|| TestCaseError::fail("admission out of range"))?;
    let workflow = shape.workflow()?;
    let contracts = shape.contracts();
    let dir = tempfile::tempdir()?;
    let db = seed(
        dir.path(),
        &workflow,
        &contracts,
        &reference.inputs,
        admission,
        prefix,
    )?;
    let mut runtime = strict_runtime(StorageRuntimeJournal::shared_strict(db.clone()))?;
    let product = match runtime.recover_product(TRACE_RUN) {
        Ok(product) => match product.cannot_resume_reason() {
            Some(reason) => format!("CannotResume({reason})"),
            None if product.is_resumable() => "Resumable".into(),
            None => "SummaryOnly".into(),
        },
        Err(error) => format!("Err({error:?})"),
    };
    let mut resume = String::from("not attempted");
    let mut driven = Err("not resumed".to_string());
    if product == "Resumable" {
        let outcome = runtime
            .recover_and_resume(TRACE_RUN)
            .map_err(|error| format!("{error:?}"));
        resume = format!("{outcome:?}");
        match outcome {
            Err(error) => driven = Err(format!("recover_and_resume failed: {error}")),
            Ok(()) => driven = drive(&mut runtime, &db, shape),
        }
    }
    let combined = db.events_for_run_full(TRACE_RUN)?;
    Ok(Recovery {
        product,
        resume,
        driven,
        combined,
    })
}

struct Verdict {
    line: String,
    findings: Vec<String>,
}

// One cold restart at boundary `length`: classify, recover, drive, then compare
// with the reference and run the safety checks. `exact` also requires exact
// row equality, which is reported separately from the projection.
fn check_boundary(
    reference: &Reference,
    shape: Shape,
    length: usize,
    exact: bool,
) -> TraceResult<Verdict> {
    let prefix = reference
        .rows
        .get(..length)
        .ok_or_else(|| TestCaseError::fail("boundary out of range"))?;
    let rec = recover_from(reference, shape, length)?;
    let workflow = shape.workflow()?;
    let mut findings = Vec::new();
    if rec.product != "Resumable" {
        findings.push(format!("product {} at a legal boundary", rec.product));
    } else if let Err(error) = &rec.driven {
        findings.push(format!("drive failed: {error}"));
    }
    if !rec.combined.starts_with(prefix) {
        findings.push("durable prefix was rewritten".into());
    }
    if let Some(difference) = first_difference(&rec.combined, &reference.rows) {
        findings.push(difference);
    }
    if exact && rec.combined != reference.rows {
        let index = rec
            .combined
            .iter()
            .zip(reference.rows.iter())
            .position(|(a, b)| a != b)
            .unwrap_or_else(|| rec.combined.len().min(reference.rows.len()));
        findings.push(format!(
            "exact rows differ (projection may still agree) at row {index}: got {:?} want {:?}",
            rec.combined.get(index),
            reference.rows.get(index)
        ));
    }
    let observation = Observation {
        product: rec.product.clone(),
        resume: rec.resume.clone(),
        tick: String::new(),
        state: None,
        combined: rec.combined.clone(),
        unreadable: None,
    };
    findings.extend(evidence_breaches(shape, prefix, &observation, &workflow)?);
    let last = prefix.last().map(label).unwrap_or_else(|| "none".into());
    let appended = rec.combined.get(length..).unwrap_or_default();
    let outcome = if findings.is_empty() {
        "completes equal to reference".to_string()
    } else {
        "FINDING".to_string()
    };
    Ok(Verdict {
        line: format!(
            "len={length:>3} last={last:<12} product={} resume={} appended=[{}] -> {outcome}",
            rec.product,
            rec.resume,
            labels_of(appended)
        ),
        findings,
    })
}

// Every finding of one cold restart per commit boundary, with the full table.
fn census_findings(shape: Shape) -> TraceResult<(Vec<String>, String)> {
    let reference = reference_run(shape)?;
    let mut table = format!("reference stimuli: {:?}\n", reference.stimuli);
    let mut findings = Vec::new();
    for length in crash_boundaries(&reference) {
        let verdict = check_boundary(&reference, shape, length, false)?;
        table.push_str(&verdict.line);
        table.push('\n');
        for finding in verdict.findings {
            findings.push(format!("len {length}: {finding}"));
        }
    }
    Ok((findings, table))
}

fn census(shape: Shape) -> TestCaseResult {
    let (findings, table) = census_findings(shape)?;
    prop_assert!(
        findings.is_empty(),
        "shape {} has {} finding(s):\n{}\nfull table (boundary -> last row -> product -> rows appended):\n{}",
        shape.name(),
        findings.len(),
        findings.join("\n"),
        table
    );
    Ok(())
}

// Stricter than the projection: every recovered history must equal the
// reference row for row, including fields the projection leaves out
// (sequence numbers, fencing tokens, retry timer detail).
fn census_exact(shape: Shape) -> TestCaseResult {
    let reference = reference_run(shape)?;
    let mut table = String::new();
    let mut findings = Vec::new();
    for length in crash_boundaries(&reference) {
        let verdict = check_boundary(&reference, shape, length, true)?;
        table.push_str(&verdict.line);
        table.push('\n');
        for finding in verdict.findings {
            findings.push(format!("len {length}: {finding}"));
        }
    }
    prop_assert!(
        findings.is_empty(),
        "shape {} has {} exact-row finding(s):\n{}\nfull table:\n{}",
        shape.name(),
        findings.len(),
        findings.join("\n"),
        table
    );
    Ok(())
}

fn exact_for(pool: &[Shape]) -> TestCaseResult {
    let mut failing = Vec::new();
    for shape in pool {
        if let Err(error) = census_exact(*shape) {
            failing.push(format!("{error:?}"));
        }
    }
    prop_assert!(failing.is_empty(), "{}", failing.join("\n"));
    Ok(())
}

// The boundaries the reference run commits at, per shape. A change in batch
// layout shows up here first.
const PINNED: [(&str, &[usize]); 12] = [
    ("ask", &[4, 9, 12, 17]),
    ("action", &[4, 9, 10, 13]),
    ("wait_action", &[4, 9, 10, 12, 13, 16]),
    ("retry", &[4, 9, 11, 14, 15, 18]),
    ("pure", &[4, 13]),
    ("repeat", &[4, 15, 23]),
    ("input_action", &[4, 6, 7, 10]),
    ("input_ask", &[4, 6, 9, 14]),
    ("input_wait", &[4, 9, 10, 13]),
    ("handler_action", &[4, 9, 10, 13]),
    ("ask_deadline", &[4, 12, 15, 20]),
    ("handler_action_ask", &[4, 9, 10, 12, 15, 20]),
];

#[test]
fn commit_boundary_census_ask_recovers_at_every_boundary() -> TestCaseResult {
    let at = Instant::now();
    with_test_time(at, Some(1_000), || census(Shape::Ask))
}

#[test]
fn commit_boundary_census_action_recovers_at_every_boundary() -> TestCaseResult {
    let at = Instant::now();
    with_test_time(at, Some(1_000), || census(Shape::Action))
}

#[test]
fn commit_boundary_census_wait_action_recovers_at_every_boundary() -> TestCaseResult {
    let at = Instant::now();
    with_test_time(at, Some(1_000), || census(Shape::Wait))
}

#[test]
fn commit_boundary_census_retry_recovers_at_every_boundary() -> TestCaseResult {
    let at = Instant::now();
    with_test_time(at, Some(1_000), || census(Shape::Retry))
}

#[test]
fn commit_boundary_census_pure_recovers_at_every_boundary() -> TestCaseResult {
    let at = Instant::now();
    with_test_time(at, Some(1_000), || census(Shape::Pure))
}

#[test]
fn commit_boundary_census_repeat_recovers_at_every_boundary() -> TestCaseResult {
    let at = Instant::now();
    with_test_time(at, Some(1_000), || census(Shape::Repeat))
}

#[test]
fn commit_boundary_census_boundaries_are_pinned() -> TestCaseResult {
    let at = Instant::now();
    with_test_time(at, Some(1_000), || -> TestCaseResult {
        let mut actual = String::new();
        let mut mismatches = Vec::new();
        for (name, expected) in PINNED {
            let shape = SHAPES
                .iter()
                .copied()
                .find(|shape| shape.name() == name)
                .ok_or_else(|| TestCaseError::fail(format!("no shape named {name}")))?;
            let reference = reference_run(shape)?;
            actual.push_str(&format!("(\"{name}\", &{:?}),\n", reference.boundaries));
            if reference.boundaries.as_slice() != expected {
                mismatches.push(name);
            }
        }
        prop_assert!(
            mismatches.is_empty(),
            "commit boundaries changed for {:?}; actual table:\n{}",
            mismatches,
            actual
        );
        Ok(())
    })
}

const EXACT_AND_CHAIN_SHAPES: [Shape; 6] = [
    Shape::Ask,
    Shape::Action,
    Shape::Wait,
    Shape::Pure,
    Shape::Repeat,
    Shape::HandlerAsk,
];

#[test]
fn commit_boundary_census_exact_rows_match_reference() -> TestCaseResult {
    let at = Instant::now();
    with_test_time(at, Some(1_000), || exact_for(&EXACT_AND_CHAIN_SHAPES))
}

mod chains {
    use super::*;
    include!("commit_boundary_census_chains.rs");
}

mod extra {
    use super::*;
    include!("commit_boundary_census_extra.rs");
}

mod accounting {
    use super::*;
    include!("commit_boundary_census_accounting.rs");
}

mod receipts {
    use super::*;
    include!("commit_boundary_census_receipts.rs");
}

// A retry scheduled after recovery at the pending first attempt writes the
// same rows as the uninterrupted run.
#[test]
fn commit_boundary_census_retry_exact_rows_match_reference() -> TestCaseResult {
    accounting::retry_rows_match_after_recovery()
}
