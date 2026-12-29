use super::*;
use crate::RuntimeResult;
use crate::journal::SharedRuntimeJournal;
use proptest::test_runner::{TestCaseError, TestCaseResult};
use proptest::{prop_assert, prop_assert_eq};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

include!("wait_sim_dst_model.rs");
include!("wait_sim_dst_trace.rs");
include!("wait_sim_dst_labels.rs");
include!("wait_sim_dst_tla.rs");
include!("two_run_wait_sim.rs");

type SimResult<T> = Result<T, TestCaseError>;

#[derive(Clone)]
struct Armed {
    schedule: Arc<AtomicBool>,
    finish: Arc<AtomicBool>,
}

impl Armed {
    fn new() -> Self {
        Self {
            schedule: Arc::new(AtomicBool::new(false)),
            finish: Arc::new(AtomicBool::new(false)),
        }
    }
}

struct ArmedRefusal {
    inner: StorageRuntimeJournal,
    armed_schedule: Arc<AtomicBool>,
    armed_finish: Arc<AtomicBool>,
}

impl RuntimeJournal for ArmedRefusal {
    fn durability_profile(&self) -> Option<vb_storage::DurabilityProfile> {
        self.inner.durability_profile()
    }

    fn storage_journal(&self) -> Option<Arc<FjallJournal>> {
        self.inner.storage_journal()
    }

    fn append(&self, event: RuntimeJournalEvent) -> RuntimeResult<()> {
        self.inner.append(event)
    }

    fn append_admission_batch(
        &self,
        events: &[RuntimeJournalEvent],
        seq: vb_storage::EventSeq,
        inputs: vb_storage::RunInputsRecord,
    ) -> RuntimeResult<()> {
        self.inner.append_admission_batch(events, seq, inputs)
    }

    fn append_sequenced(
        &self,
        event: RuntimeJournalEvent,
        seq: vb_storage::EventSeq,
    ) -> RuntimeResult<()> {
        self.append_sequenced_batch(&[event], seq)
    }

    fn convert_to_storage_event(
        &self,
        event: RuntimeJournalEvent,
        seq: vb_storage::EventSeq,
    ) -> RuntimeResult<JournalEvent> {
        self.inner.convert_to_storage_event(event, seq)
    }

    fn append_sequenced_batch(
        &self,
        events: &[RuntimeJournalEvent],
        seq: vb_storage::EventSeq,
    ) -> RuntimeResult<()> {
        for event in events {
            let refusal = match event {
                RuntimeJournalEvent::WaitScheduled { run, step }
                    if *run == TRACE_RUN && step.get() == 2 =>
                {
                    Some((&self.armed_schedule, "refused_second_schedule"))
                }
                RuntimeJournalEvent::RunFinished { run, .. } if *run == TRACE_RUN => {
                    Some((&self.armed_finish, "refused_finish"))
                }
                _ => None,
            };
            if let Some((armed, operation)) = refusal
                && armed.swap(false, Ordering::SeqCst)
            {
                return Err(RuntimeError::UnsupportedOperation { operation });
            }
        }
        self.inner.append_sequenced_batch(events, seq)
    }

    fn probe(&self) -> RuntimeResult<()> {
        self.inner.probe()
    }
}

fn error_label(error: &RuntimeError) -> String {
    match error {
        RuntimeError::QueueFull => "QueueFull".to_owned(),
        RuntimeError::RunAlreadyExists => "RunAlreadyExists".to_owned(),
        RuntimeError::AdmissionHeaderPersistenceFailed { .. } => {
            "AdmissionHeaderPersistenceFailed".to_owned()
        }
        other => format!("{other:?}"),
    }
}

fn outcome_of_unit(result: RuntimeResult<()>) -> Outcome {
    match result {
        Ok(()) => Outcome::Accepted,
        Err(RuntimeError::InvalidTimerFire) => Outcome::InvalidTimerFire,
        Err(RuntimeError::RunNotFound) => Outcome::RunNotFound,
        Err(RuntimeError::UnsupportedOperation {
            operation: "refused_second_schedule" | "refused_finish",
        }) => Outcome::Refused,
        Err(error) => Outcome::Rejected(error_label(&error)),
    }
}

fn outcome_of_tick(result: RuntimeResult<bool>) -> Outcome {
    match result {
        Ok(true) => Outcome::Accepted,
        Ok(false) => Outcome::Rejected("ShutDown".to_owned()),
        Err(error) => outcome_of_unit(Err(error)),
    }
}

fn runtime_on(db: &Arc<FjallJournal>, armed: &Armed) -> SimResult<Runtime> {
    let port: SharedRuntimeJournal = Arc::new(ArmedRefusal {
        inner: StorageRuntimeJournal::strict(Arc::clone(db)),
        armed_schedule: Arc::clone(&armed.schedule),
        armed_finish: Arc::clone(&armed.finish),
    });
    Ok(Runtime::new(
        NonZeroUsize::MIN,
        ShardConfig {
            policy: RuntimePolicy::Strict,
            command_queue_capacity: MODEL_QUEUE_CAPACITY,
            ..runtime_config()
        },
        port,
    )?)
}

fn rows_of(events: &[JournalEvent]) -> SimResult<(Vec<Row>, Option<(&'static str, String)>)> {
    let mut rows = Vec::new();
    let mut problem: Option<(&'static str, String)> = None;
    for (index, event) in events.iter().enumerate() {
        let expected_seq = u64::try_from(index)?;
        if problem.is_none() && event.run_id() != TRACE_RUN {
            problem = Some(("run-id", format!("row {index} belongs to another run")));
        }
        if problem.is_none() && event.seq().get() != expected_seq {
            problem = Some((
                "seq-contiguity",
                format!("row {index} has sequence {}", event.seq().get()),
            ));
        }
        match event {
            JournalEvent::WaitScheduledEvent { step, attempt, .. } => {
                if problem.is_none() && *attempt != 1 {
                    problem = Some(("attempt", format!("schedule attempt {attempt}")));
                }
                rows.push(Row::Scheduled(step.get()));
            }
            JournalEvent::WaitResolvedEvent { step, attempt, .. } => {
                if problem.is_none() && *attempt != 1 {
                    problem = Some(("attempt", format!("resolution attempt {attempt}")));
                }
                rows.push(Row::Resolved(step.get()));
            }
            JournalEvent::RunFinished {
                result, attempt, ..
            } => {
                if problem.is_none() && (*result, *attempt) != (SlotIdx::ZERO, 1) {
                    problem = Some((
                        "attempt",
                        "finish with unexpected result or attempt".to_owned(),
                    ));
                }
                rows.push(Row::Finished);
            }
            _ => {}
        }
    }
    for wait in [1u16, 2u16] {
        let resolved = rows
            .iter()
            .filter(|row| **row == Row::Resolved(wait))
            .count();
        if problem.is_none() && resolved > 1 {
            problem = Some((
                "duplicate-resolution",
                format!("wait {wait} resolved {resolved} times"),
            ));
        }
    }
    Ok((rows, problem))
}

struct Rig {
    dir: PathBuf,
    digest: WorkflowDigest,
    at: Instant,
    armed: Armed,
    db: Option<Arc<FjallJournal>>,
    runtime: Option<Runtime>,
    first: Option<TimerEntry>,
    second: Option<TimerEntry>,
}

impl Rig {
    fn open(dir: &Path, at: Instant) -> SimResult<Self> {
        let db = Arc::new(FjallJournal::open(dir, None)?);
        let workflow = strict_workflow()?;
        vb_storage::submit_artifact_with_contracts(&db, &workflow, RuntimePolicy::Strict, &[])?;
        let armed = Armed::new();
        let runtime = runtime_on(&db, &armed)?;
        Ok(Self {
            dir: dir.to_path_buf(),
            digest: workflow.digest(),
            at,
            armed,
            db: Some(db),
            runtime: Some(runtime),
            first: None,
            second: None,
        })
    }

    fn runtime(&self) -> SimResult<&Runtime> {
        self.runtime
            .as_ref()
            .ok_or_else(|| TestCaseError::fail("runtime is not open"))
    }

    fn runtime_mut(&mut self) -> SimResult<&mut Runtime> {
        self.runtime
            .as_mut()
            .ok_or_else(|| TestCaseError::fail("runtime is not open"))
    }

    fn events(&self) -> SimResult<Vec<JournalEvent>> {
        let db = self
            .db
            .as_ref()
            .ok_or_else(|| TestCaseError::fail("journal is not open"))?;
        Ok(db.events_for_run_full(TRACE_RUN)?)
    }

    fn reopen(&mut self) -> SimResult<bool> {
        self.runtime = None;
        self.db = None;
        self.armed = Armed::new();
        let db = Arc::new(FjallJournal::open(&self.dir, None)?);
        let runtime = runtime_on(&db, &self.armed)?;
        let rows = db.events_for_run_full(TRACE_RUN)?;
        let finished = rows
            .iter()
            .any(|event| matches!(event, JournalEvent::RunFinished { .. }));
        let needs_tick = !rows.is_empty() && !finished;
        if needs_tick {
            match runtime.recover_product(TRACE_RUN)? {
                crate::recovery::RuntimeRecoveryProduct::Resumable(_) => {
                    runtime.recover_and_resume(TRACE_RUN)?;
                }
                other => {
                    return Err(TestCaseError::fail(format!(
                        "cold recovery returned {other:?}"
                    )));
                }
            }
        }
        self.db = Some(db);
        self.runtime = Some(runtime);
        Ok(needs_tick)
    }

    fn fire(&self, token: Option<TimerEntry>) -> SimResult<Outcome> {
        let entry = token.unwrap_or(TimerEntry {
            run: TRACE_RUN,
            generation: u64::MAX,
            deadline: self.at,
            kind: PendingTimerKind::Wait,
        });
        Ok(outcome_of_unit(self.runtime()?.timer_entry_fired(entry)))
    }

    fn observe(&mut self, rows: &[Row]) -> SimResult<Observation> {
        let runtime = self
            .runtime
            .as_ref()
            .ok_or_else(|| TestCaseError::fail("runtime is not open"))?;
        let (pc, executed) = match runtime.inspect_run_state(TRACE_RUN) {
            Ok(state) => (Some(state.frame.pc().get()), Some(state.frame.executed())),
            Err(RuntimeError::RunNotFound) => (None, None),
            Err(error) => return Err(TestCaseError::fail(format!("inspect failed: {error:?}"))),
        };
        let pending = match runtime.capture_timer_entry(TRACE_RUN) {
            Ok(entry) => {
                let slot = match rows.last() {
                    Some(Row::Scheduled(1)) => Some(&mut self.first),
                    Some(Row::Scheduled(2)) => Some(&mut self.second),
                    _ => None,
                };
                if let Some(slot) = slot.filter(|slot| slot.is_none()) {
                    *slot = Some(entry);
                }
                if self.first == Some(entry) {
                    Pending::First
                } else if self.second == Some(entry) {
                    Pending::Second
                } else {
                    Pending::Other
                }
            }
            Err(RuntimeError::InvalidTimerFire | RuntimeError::RunNotFound) => Pending::None,
            Err(error) => return Err(TestCaseError::fail(format!("capture failed: {error:?}"))),
        };
        let queued = runtime.shard_status(0)?.command_queue_depth;
        Ok(Observation {
            pc,
            executed,
            pending,
            queued,
            rows: rows.to_vec(),
            completed: rows.contains(&Row::Finished),
        })
    }
}

#[derive(Debug, Default)]
struct Trace {
    ops: Vec<Op>,
    steps: Vec<Step>,
    visits: Vec<(Model, Op, Outcome)>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Divergence {
    index: usize,
    op: Op,
    kind: String,
    reason: String,
    expected: Step,
    actual: Step,
    ops: Vec<Op>,
}

struct Driver {
    rig: Rig,
    model: Model,
    variant: Variant,
    trace: Trace,
    expected_events: Vec<JournalEvent>,
    prev_executed: Option<u64>,
}

fn field_difference(expected: &Observation, actual: &Observation) -> Option<&'static str> {
    if expected.pc != actual.pc {
        Some("pc")
    } else if expected.executed != actual.executed {
        Some("executed")
    } else if expected.pending != actual.pending {
        Some("pending")
    } else if expected.queued != actual.queued {
        Some("queued")
    } else if expected.rows != actual.rows {
        Some("rows")
    } else if expected.completed != actual.completed {
        Some("completed")
    } else {
        None
    }
}

impl Driver {
    fn check_history(&mut self, events: Vec<JournalEvent>) -> Option<(String, String)> {
        let phase = self.model.phase;
        let length = match phase {
            Phase::New => 0,
            Phase::W1 => 10,
            Phase::R1 => 11,
            Phase::W2 => 14,
            Phase::R2 => 15,
            Phase::Done => 18,
        };
        if phase == Phase::W1 && self.expected_events.is_empty() {
            return match strict_timer_dst::strict_timer_recovery::expected_history(
                events,
                self.rig.digest,
            ) {
                Ok(full) => {
                    self.expected_events = full;
                    None
                }
                Err(error) => Some(("admission-history".into(), error.to_string())),
            };
        }
        let Some(expected) = self.expected_events.get(..length) else {
            return Some((
                "durable-history".into(),
                format!("missing reference prefix for {phase:?}"),
            ));
        };
        first_difference(&events, expected)
            .map(|detail| ("durable-history".into(), format!("{phase:?}: {detail}")))
    }

    fn exec(&mut self, op: Op) -> SimResult<Result<(), Divergence>> {
        let before = self.model.clone();
        let (expected_outcome, next_model) = self.model.step(op, self.variant);
        let actual_outcome = match op {
            Op::Submit => {
                let workflow = strict_workflow()?;
                outcome_of_unit(self.rig.runtime()?.submit_direct_with_grants_and_contracts(
                    TRACE_RUN,
                    workflow,
                    CapabilitySet::empty(),
                    Box::default(),
                ))
            }
            Op::Tick => outcome_of_tick(self.rig.runtime_mut()?.tick_all()),
            Op::FireFirst => {
                let token = self.rig.first;
                self.rig.fire(token)?
            }
            Op::FireSecond => {
                let token = self.rig.second;
                self.rig.fire(token)?
            }
            Op::ArmRefusal => {
                self.rig.armed.schedule.store(true, Ordering::SeqCst);
                Outcome::Accepted
            }
            Op::ArmFinishRefusal => {
                self.rig.armed.finish.store(true, Ordering::SeqCst);
                Outcome::Accepted
            }
            Op::Reopen => {
                if self.rig.reopen()? {
                    outcome_of_tick(self.rig.runtime_mut()?.tick_all())
                } else {
                    Outcome::Accepted
                }
            }
        };
        self.trace.ops.push(op);
        let events = self.rig.events()?;
        let (rows, problem) = rows_of(&events)?;
        let observation = self.rig.observe(&rows)?;
        let executed = observation.executed;
        let expected = Step {
            outcome: expected_outcome.clone(),
            observation: next_model.observation(),
        };
        let actual = Step {
            outcome: actual_outcome.clone(),
            observation,
        };
        self.trace
            .visits
            .push((before, op, expected_outcome.clone()));
        self.trace.steps.push(actual.clone());
        self.model = next_model;

        let index = self.trace.ops.len().saturating_sub(1);
        let mismatch = if let Some((kind, detail)) = problem {
            Some((kind.to_owned(), detail))
        } else if let Some(problem) = self.check_history(events) {
            Some(problem)
        } else if matches!((self.prev_executed, executed), (Some(before), Some(now)) if now < before)
        {
            Some((
                "executed-decrease".to_owned(),
                "executed count moved backwards".to_owned(),
            ))
        } else if expected.outcome != actual.outcome {
            Some((
                "outcome".to_owned(),
                format!("expected {:?} got {:?}", expected.outcome, actual.outcome),
            ))
        } else {
            field_difference(&expected.observation, &actual.observation)
                .map(|field| (field.to_owned(), format!("model {field} differs")))
        };
        if let Some(value) = executed {
            self.prev_executed = Some(value);
        }
        Ok(match mismatch {
            None => Ok(()),
            Some((kind, reason)) => Err(Divergence {
                index,
                op,
                kind,
                reason,
                expected,
                actual,
                ops: self.trace.ops.clone(),
            }),
        })
    }
}

const HEAL_BOUND: usize = 12;

fn converged_rows() -> Vec<Row> {
    vec![
        Row::Scheduled(1),
        Row::Resolved(1),
        Row::Scheduled(2),
        Row::Resolved(2),
        Row::Finished,
    ]
}

enum ScheduleEnd {
    Heal,
    RecordedPrefix,
    RecordedConvergence,
}

const CONVERGENCE_REASON: &str = "heal stopped in ";

fn drive(
    ops: &[Op],
    variant: Variant,
    dir: &Path,
    at: Instant,
    end: ScheduleEnd,
) -> SimResult<Result<Trace, Divergence>> {
    let mut driver = Driver {
        rig: Rig::open(dir, at)?,
        model: Model::start(),
        variant,
        trace: Trace::default(),
        expected_events: Vec::new(),
        prev_executed: None,
    };
    for op in ops {
        if let Err(divergence) = driver.exec(*op)? {
            return Ok(Err(divergence));
        }
    }
    if matches!(end, ScheduleEnd::RecordedPrefix) {
        return Ok(Ok(driver.trace));
    }
    if matches!(end, ScheduleEnd::Heal) {
        for _ in 0..HEAL_BOUND {
            let Some(op) = heal_op(&driver.model) else {
                break;
            };
            if let Err(divergence) = driver.exec(op)? {
                return Ok(Err(divergence));
            }
        }
    }
    if driver.model.phase != Phase::Done || driver.model.rows != converged_rows() {
        let last = driver.trace.ops.last().copied().unwrap_or(Op::Tick);
        let index = driver.trace.ops.len().saturating_sub(1);
        let step = driver
            .trace
            .steps
            .last()
            .cloned()
            .ok_or_else(|| TestCaseError::fail("heal suffix produced no steps"))?;
        return Ok(Err(Divergence {
            index,
            op: last,
            kind: "convergence".to_owned(),
            reason: format!("{CONVERGENCE_REASON}{:?}", driver.model.phase),
            expected: Step {
                outcome: Outcome::Accepted,
                observation: driver.model.observation(),
            },
            actual: step,
            ops: driver.trace.ops.clone(),
        }));
    }
    Ok(Ok(driver.trace))
}

fn run_schedule(ops: &[Op], variant: Variant) -> SimResult<Result<Trace, Divergence>> {
    run_ops(ops, variant, ScheduleEnd::Heal)
}

fn run_ops(ops: &[Op], variant: Variant, end: ScheduleEnd) -> SimResult<Result<Trace, Divergence>> {
    let dir = tempfile::tempdir()?;
    let at = Instant::now();
    with_test_time(at, Some(1_000), || drive(ops, variant, dir.path(), at, end))
}

fn minimize(ops: &[Op], kind: &str, variant: Variant) -> SimResult<(Vec<Op>, Divergence)> {
    let mut current = ops.to_vec();
    let mut best = match run_schedule(&current, variant)? {
        Ok(_) => return Err(TestCaseError::fail("schedule to minimize does not diverge")),
        Err(divergence) if divergence.kind == kind => divergence,
        Err(_) => {
            return Err(TestCaseError::fail(
                "divergence kind changed during minimization",
            ));
        }
    };
    let mut index = 0usize;
    while index < current.len() {
        let mut candidate = current.clone();
        candidate.remove(index);
        match run_schedule(&candidate, variant)? {
            Err(divergence) if divergence.kind == kind => {
                current = candidate;
                best = divergence;
            }
            _ => index = index.saturating_add(1),
        }
    }
    Ok((current, best))
}

fn minimize_or_original(ops: &[Op], original: Divergence) -> (Divergence, Option<TestCaseError>) {
    match minimize(ops, &original.kind, Variant::Reference) {
        Ok((_, reduced)) => (reduced, None),
        Err(error) => (original, Some(error)),
    }
}

struct SplitMix64(u64);

impl SplitMix64 {
    fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    fn below(&mut self, bound: u64) -> u64 {
        self.next_u64().checked_rem(bound).unwrap_or(0)
    }
}

fn cached_coverage_plan() -> &'static [Vec<Op>] {
    static PLAN: std::sync::OnceLock<Vec<Vec<Op>>> = std::sync::OnceLock::new();
    PLAN.get_or_init(coverage_plan)
}

fn schedule_for_case(seed: u64, case: u64) -> Vec<Op> {
    let plan = cached_coverage_plan();
    if let Some(planned) = usize::try_from(case).ok().and_then(|index| plan.get(index)) {
        return planned.clone();
    }
    let mut rng = SplitMix64(seed);
    let length = usize::try_from(1 + rng.below(24)).unwrap_or(1);
    let mut model = Model::start();
    let mut tried = std::collections::HashSet::new();
    let mut ops = Vec::with_capacity(length);
    for _ in 0..length {
        let fresh: Vec<Op> = ALL_OPS
            .iter()
            .copied()
            .filter(|op| !tried.contains(&(model.clone(), *op)))
            .collect();
        let pool = if fresh.is_empty() || rng.below(4) == 0 {
            ALL_OPS.to_vec()
        } else {
            fresh
        };
        let choice = usize::try_from(rng.below(pool.len() as u64)).unwrap_or(0);
        let op = pool.get(choice).copied().unwrap_or(Op::Tick);
        tried.insert((model.clone(), op));
        model = model.step(op, Variant::Reference).1;
        ops.push(op);
    }
    ops
}

const FNV_OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
const FNV_PRIME: u64 = 0x0000_0100_0000_01b3;

fn fnv1a(mut hash: u64, bytes: &[u8]) -> u64 {
    for byte in bytes {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(FNV_PRIME);
    }
    hash
}

fn env_u64(name: &str, default: u64) -> SimResult<u64> {
    match std::env::var(name) {
        Ok(value) => Ok(value.parse::<u64>()?),
        Err(std::env::VarError::NotPresent) => Ok(default),
        Err(error) => Err(TestCaseError::fail(format!("{name}: {error}"))),
    }
}

fn revision() -> String {
    std::env::var("VB_DST_REVISION")
        .ok()
        .map(|value| value.split_whitespace().collect::<Vec<_>>().join("-"))
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| "unknown".to_owned())
}

fn write_artifact(name: &str, body: &str) -> SimResult<Option<PathBuf>> {
    let Ok(dir) = std::env::var("VB_DST_ARTIFACT_DIR") else {
        return Ok(None);
    };
    let path = Path::new(&dir).join(name);
    std::fs::write(&path, body)?;
    Ok(Some(path))
}

fn record_failure(seed: u64, suffix: &str, failure: &Divergence) -> SimResult<String> {
    let body = render_trace(&revision(), seed, TraceBody::Failure(failure))?;
    let name = format!("wait-sim-failure-{seed}{suffix}.trace");
    let location = match write_artifact(&name, &body)? {
        Some(path) => path.display().to_string(),
        None => "VB_DST_ARTIFACT_DIR not set".to_owned(),
    };
    Ok(format!(
        "seed {seed} diverged at op {} ({}): {}; recorded {} ops, trace {location}",
        failure.index,
        failure.kind,
        failure.reason,
        failure.ops.len()
    ))
}

fn run_reproduction(seed: u64, ops: &[Op], suffix: &str) -> SimResult<Trace> {
    match run_schedule(ops, Variant::Reference)? {
        Ok(trace) => Ok(trace),
        Err(failure) => Err(TestCaseError::fail(record_failure(seed, suffix, &failure)?)),
    }
}

fn sequence_from_code(code: usize, length: usize) -> Vec<Op> {
    let mut rest = code;
    let mut ops = Vec::with_capacity(length);
    for _ in 0..length {
        let digit = rest.checked_rem(ALL_OPS.len()).unwrap_or(0);
        ops.push(ALL_OPS.get(digit).copied().unwrap_or(Op::Tick));
        rest = rest.checked_div(ALL_OPS.len()).unwrap_or(0);
    }
    ops
}

fn case_seed(first: u64, offset: u64) -> u64 {
    first.wrapping_add(offset)
}

#[test]
fn wait_sim_dst_terminal_identity_survives_reopen() -> TestCaseResult {
    use Op::{FireSecond, Reopen, Submit, Tick};
    let trace = run_reproduction(
        3,
        &[
            Submit, Tick, Tick, Tick, Submit, Tick, FireSecond, Reopen, Submit, Tick, FireSecond,
        ],
        "-terminal-identity",
    )?;
    let [_, _, _, finished, _, warm, stale, _, _, cold, missing] = trace.steps.as_slice() else {
        return Err(TestCaseError::fail("unexpected terminal replay length"));
    };
    prop_assert!(finished.observation.completed);
    for rejected in [warm, cold] {
        prop_assert_eq!(
            &rejected.outcome,
            &Outcome::Rejected("RunAlreadyExists".into())
        );
        prop_assert_eq!(&rejected.observation, &finished.observation);
    }
    prop_assert_eq!(&stale.outcome, &Outcome::InvalidTimerFire);
    prop_assert_eq!(&missing.outcome, &Outcome::RunNotFound);
    Ok(())
}

#[test]
fn wait_sim_dst_seeded_histories_match_reference() -> TestCaseResult {
    let first_seed = env_u64("VB_DST_SEED", 0)?;
    let cases = env_u64("VB_DST_CASES", 128)?.min(4096);
    let reachable = enumerate_reachable();
    let mut hit_transitions = std::collections::HashSet::new();
    let mut hit_faults = std::collections::BTreeSet::new();
    let mut total_ops = 0u64;
    let mut digest = FNV_OFFSET;
    for offset in 0..cases {
        let seed = case_seed(first_seed, offset);
        let ops = schedule_for_case(seed, offset);
        total_ops = total_ops.saturating_add(u64::try_from(ops.len())?);
        match run_schedule(&ops, Variant::Reference)? {
            Ok(trace) => {
                for (state, op, outcome) in &trace.visits {
                    for fault in faults_of(state, *op, outcome) {
                        hit_faults.insert(fault);
                    }
                    hit_transitions.insert((state.clone(), *op, outcome.clone()));
                }
                for step in &trace.steps {
                    digest = fnv1a(digest, format!("{step:?}").as_bytes());
                    digest = fnv1a(digest, b"\n");
                }
            }
            Err(divergence) => {
                let (failure, shrink_error) = minimize_or_original(&ops, divergence);
                let message = record_failure(seed, "", &failure)?;
                return Err(TestCaseError::fail(match shrink_error {
                    Some(error) => {
                        format!("{message}; retained original after shrink error: {error}")
                    }
                    None => message,
                }));
            }
        }
    }
    let hit = reachable
        .transitions
        .iter()
        .filter(|transition| hit_transitions.contains(*transition))
        .count();
    let coverage = format!(
        "wait-sim-v1 seeds={cases} ops={total_ops} transitions={hit}/{} faults={}/{} digest={digest:016x}",
        reachable.transitions.len(),
        hit_faults.len(),
        reachable.faults.len(),
    );
    write_artifact("wait-sim-coverage.txt", &format!("{coverage}\n"))?;
    if cases >= 128 {
        prop_assert_eq!(
            hit,
            reachable.transitions.len(),
            "unexercised model transitions"
        );
        prop_assert_eq!(
            hit_faults.len(),
            FAULT_CLASSES.len(),
            "unexercised fault classes"
        );
    }
    Ok(())
}

#[test]
fn wait_sim_dst_identical_seeds_reproduce_history() -> TestCaseResult {
    prop_assert_eq!(case_seed(u64::MAX, 1), 0);
    let case = u64::try_from(cached_coverage_plan().len())?;
    prop_assert!(
        schedule_for_case(0, case) != schedule_for_case(1, case),
        "changing the seed did not change the generated schedule"
    );
    let first_seed = env_u64("VB_DST_SEED", 0)?;
    for offset in 0..16u64 {
        let seed = case_seed(first_seed, offset);
        let first_ops = schedule_for_case(seed, case);
        let second_ops = schedule_for_case(seed, case);
        prop_assert_eq!(&first_ops, &second_ops, "schedule for seed {}", seed);
        let first = run_reproduction(seed, &first_ops, "-repeat-1");
        let second = run_reproduction(seed, &second_ops, "-repeat-2");
        let (first, second) = (first?, second?);
        prop_assert_eq!(&first.steps, &second.steps, "seed {}", seed);
        let digest = |trace: &Trace| {
            trace.steps.iter().fold(FNV_OFFSET, |hash, step| {
                fnv1a(fnv1a(hash, format!("{step:?}").as_bytes()), b"\n")
            })
        };
        prop_assert_eq!(digest(&first), digest(&second));
    }
    Ok(())
}

#[test]
fn wait_sim_dst_exhaustive_short_schedules() -> TestCaseResult {
    let depth = usize::try_from(env_u64("VB_DST_EXHAUSTIVE_DEPTH", 3)?)?;
    let mut checked = 0usize;
    for length in 0..=depth {
        let total = ALL_OPS
            .len()
            .checked_pow(u32::try_from(length)?)
            .unwrap_or(0);
        for code in 0..total {
            let mut ops = vec![Op::Submit];
            ops.extend(sequence_from_code(code, length));
            if let Err(divergence) = run_schedule(&ops, Variant::Reference)? {
                return Err(TestCaseError::fail(format!(
                    "schedule {ops:?} diverged at op {} ({}): {}",
                    divergence.index, divergence.kind, divergence.reason
                )));
            }
            checked = checked.saturating_add(1);
        }
    }
    prop_assert!(checked > 0);
    Ok(())
}

enum TraceSource {
    Fixture,
    Exact,
    Fixed,
}

fn replay_trace_file(path: &Path, source: TraceSource) -> SimResult<Trace> {
    let text = std::fs::read_to_string(path)?;
    let parsed = parse_trace(&text).map_err(TestCaseError::fail)?;
    replay_recording(path, &parsed, source, Variant::Reference)
}

fn replay_recording(
    path: &Path,
    parsed: &ParsedTrace,
    source: TraceSource,
    variant: Variant,
) -> SimResult<Trace> {
    let end = match (&parsed.divergence, &source) {
        (None, TraceSource::Fixture) => ScheduleEnd::Heal,
        (Some(_), TraceSource::Fixture) => {
            return Err(TestCaseError::fail(format!(
                "{} is a regression trace with a recorded divergence",
                path.display()
            )));
        }
        (None, _) => return Err(TestCaseError::fail("missing recorded divergence")),
        (Some(d), _) if d.reason.starts_with(CONVERGENCE_REASON) => {
            ScheduleEnd::RecordedConvergence
        }
        (Some(_), _) => ScheduleEnd::RecordedPrefix,
    };
    let replay = run_ops(&parsed.ops, variant, end)?;
    match (replay, &parsed.divergence, source) {
        (Ok(_), Some(recorded), TraceSource::Exact) => Err(TestCaseError::fail(format!(
            "recorded failure at op {} not reproduced; use --fixed to check the repair",
            recorded.index
        ))),
        (Err(failure), Some(recorded), TraceSource::Exact) => {
            let observed = ParsedDivergence::from(&failure);
            if &observed != recorded {
                return Err(TestCaseError::fail(format!(
                    "divergence mismatch: recorded {recorded:?}, observed {observed:?}"
                )));
            }
            Err(TestCaseError::fail(format!(
                "reproduced recorded failure at op {}: {}",
                failure.index, failure.reason
            )))
        }
        (Ok(trace), Some(recorded), TraceSource::Fixed) => {
            let step = trace
                .steps
                .get(recorded.index)
                .ok_or_else(|| TestCaseError::fail("missing recorded step"))?;
            prop_assert_eq!(
                format!("{step:?}"),
                recorded.expected.as_str(),
                "repaired step differs from recorded expectation"
            );
            Ok(trace)
        }
        (Err(failure), _, _) => Err(TestCaseError::fail(format!(
            "{} diverged at op {} ({}): {}",
            path.display(),
            failure.index,
            failure.kind,
            failure.reason
        ))),
        (Ok(trace), _, _) => Ok(trace),
    }
}

#[test]
fn wait_sim_dst_replays_regression_traces() -> TestCaseResult {
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/wait_sim");
    let mut paths = Vec::new();
    for entry in std::fs::read_dir(&fixtures)? {
        let path = entry?.path();
        if path.extension().is_some_and(|ext| ext == "trace") {
            paths.push(path);
        }
    }
    paths.sort();
    prop_assert!(
        paths.len() >= 3,
        "expected at least three regression traces"
    );
    for path in paths {
        replay_trace_file(&path, TraceSource::Fixture)?;
    }
    if let Some(extra) = std::env::var_os("VB_DST_SIM_TRACE") {
        let mode = match std::env::var("VB_DST_SIM_MODE").as_deref() {
            Ok("exact") | Err(std::env::VarError::NotPresent) => TraceSource::Exact,
            Ok("fixed") => TraceSource::Fixed,
            _ => return Err(TestCaseError::fail("invalid wait replay mode")),
        };
        replay_trace_file(Path::new(&extra), mode)?;
    }
    Ok(())
}

#[test]
fn wait_sim_dst_reducer_keeps_first_divergence() -> TestCaseResult {
    let schedule = [
        Op::Submit,
        Op::Tick,
        Op::FireFirst,
        Op::Tick,
        Op::Reopen,
        Op::Tick,
    ];
    let first = match run_schedule(&schedule, Variant::ForgetReopenCharge)? {
        Ok(_) => return Err(TestCaseError::fail("wrong model was not detected")),
        Err(divergence) => divergence,
    };
    prop_assert_eq!(first.kind.as_str(), "executed");
    let (retained, shrink_error) = minimize_or_original(&schedule, first.clone());
    let Some(TestCaseError::Fail(reason)) = shrink_error else {
        return Err(TestCaseError::fail("expected the reference shrink to fail"));
    };
    prop_assert_eq!(reason.message(), "schedule to minimize does not diverge");
    prop_assert_eq!(&retained, &first);
    let (minimal, divergence) = minimize(&schedule, &first.kind, Variant::ForgetReopenCharge)?;
    prop_assert!(minimal.len() <= schedule.len());
    prop_assert_eq!(divergence.kind.as_str(), "executed");
    let body = render_trace("reducer-test", 0, TraceBody::Failure(&divergence))?;
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("wait-sim-failure-reducer.trace");
    std::fs::write(&path, &body)?;
    let parsed = parse_trace(&std::fs::read_to_string(&path)?).map_err(TestCaseError::fail)?;
    prop_assert_eq!(&parsed.ops, &divergence.ops);
    prop_assert_eq!(parsed.ops.get(..minimal.len()), Some(minimal.as_slice()));
    let reproduced = run_ops(
        &parsed.ops,
        Variant::ForgetReopenCharge,
        ScheduleEnd::RecordedPrefix,
    )?
    .err()
    .ok_or_else(|| TestCaseError::fail("recorded divergence was not reproduced"))?;
    prop_assert_eq!(reproduced, divergence);
    prop_assert!(replay_trace_file(&path, TraceSource::Fixture).is_err());
    let exact = |record: &ParsedTrace| {
        replay_recording(
            &path,
            record,
            TraceSource::Exact,
            Variant::ForgetReopenCharge,
        )
    };
    prop_assert!(
        matches!(exact(&parsed), Err(e) if e.to_string().contains("reproduced recorded failure"))
    );
    for field in ["index", "reason", "expected", "actual"] {
        let mut altered = parse_trace(&body).map_err(TestCaseError::fail)?;
        let row = altered
            .divergence
            .as_mut()
            .ok_or_else(|| TestCaseError::fail("no failure"))?;
        match field {
            "index" => {
                row.index = row
                    .index
                    .checked_sub(1)
                    .ok_or_else(|| TestCaseError::fail("missing earlier operation"))?
            }
            "reason" => row.reason.push('!'),
            "expected" => row.expected.push('!'),
            _ => row.actual.push('!'),
        }
        prop_assert!(
            matches!(exact(&altered), Err(e) if e.to_string().contains("divergence mismatch")),
            "undetected change to {}",
            field
        );
    }
    prop_assert!(
        matches!(replay_trace_file(&path, TraceSource::Fixed), Err(e) if e.to_string().contains("repaired step differs"))
    );
    Ok(())
}

#[test]
fn wait_sim_dst_sequence_codes_enumerate_all_ops() -> TestCaseResult {
    prop_assert_eq!(sequence_from_code(0, 2), vec![Op::Submit, Op::Submit]);
    prop_assert_eq!(sequence_from_code(1, 1), vec![Op::Tick]);
    prop_assert_eq!(schedule_for_case(7, 3), schedule_for_case(7, 3));
    Ok(())
}

#[test]
fn wait_sim_dst_model_invariants_hold_on_all_reachable_states() -> TestCaseResult {
    let converged = converged_rows();
    let mut seen = std::collections::HashSet::new();
    let mut frontier = std::collections::VecDeque::new();
    seen.insert(Model::start());
    frontier.push_back(Model::start());
    let mut transitions = 0usize;
    while let Some(state) = frontier.pop_front() {
        let mut healing = state.clone();
        let mut steps = 0usize;
        while let Some(op) = heal_op(&healing) {
            steps = steps.saturating_add(1);
            prop_assert!(steps <= HEAL_BOUND, "heal from {state:?} exceeds the bound");
            healing = healing.step(op, Variant::Reference).1;
        }
        prop_assert_eq!(healing.phase, Phase::Done, "heal from {:?}", state);
        prop_assert_eq!(&healing.rows, &converged, "heal from {:?}", state);

        for op in ALL_OPS {
            let (outcome, next) = state.step(op, Variant::Reference);
            transitions = transitions.saturating_add(1);
            prop_assert!(
                converged.starts_with(&next.rows),
                "rows {:?} not a prefix after {op:?} from {state:?}",
                next.rows
            );
            for wait in [1u16, 2u16] {
                let resolved = next
                    .rows
                    .iter()
                    .filter(|row| **row == Row::Resolved(wait))
                    .count();
                prop_assert!(resolved <= 1, "wait {wait} resolved twice after {op:?}");
            }
            prop_assert!(
                next.executed >= state.executed,
                "executed fell after {op:?} from {state:?}"
            );
            if matches!(
                outcome,
                Outcome::InvalidTimerFire | Outcome::RunNotFound | Outcome::Rejected(_)
            ) {
                prop_assert_eq!(&next.rows, &state.rows, "{:?} changed rows", op);
            }
            if seen.insert(next.clone()) {
                frontier.push_back(next);
            }
        }
    }
    prop_assert!(transitions > 0 && seen.len() > 1);
    Ok(())
}
