// Independent reference model for the consecutive-WaitUntil workflow:
// SetConst -> WaitUntil(1) -> WaitUntil(2) -> Finish.
//
// This file is pure data. It makes no call into vb_runtime, vb_storage or
// vb_core logic. Transitions follow the workflow's intended semantics: a wait
// is charged when it is durably scheduled, a delivery is accepted only while
// its timer is the current one, and each refusal is a one-shot failure of the
// next batch that schedules wait 2 or finishes the run. Places where production
// behaviour is a legitimate contract carry a `contract:` comment naming the
// test or the source that establishes it.

/// Capacity of the shard command FIFO in the simulated runtime. The driver
/// configures the production queue with the same bound.
const MODEL_QUEUE_CAPACITY: usize = 2;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Op {
    Submit,
    Tick,
    FireFirst,
    FireSecond,
    ArmRefusal,
    ArmFinishRefusal,
    Reopen,
}

const ALL_OPS: [Op; 7] = [
    Op::Submit,
    Op::Tick,
    Op::FireFirst,
    Op::FireSecond,
    Op::ArmRefusal,
    Op::ArmFinishRefusal,
    Op::Reopen,
];

impl Op {
    const fn name(self) -> &'static str {
        match self {
            Op::Submit => "Submit",
            Op::Tick => "Tick",
            Op::FireFirst => "FireFirst",
            Op::FireSecond => "FireSecond",
            Op::ArmRefusal => "ArmRefusal",
            Op::ArmFinishRefusal => "ArmFinishRefusal",
            Op::Reopen => "Reopen",
        }
    }

    fn parse(name: &str) -> Option<Op> {
        ALL_OPS.iter().copied().find(|op| op.name() == name)
    }
}

/// Durable phase of the single run.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Phase {
    /// Not submitted: no durable rows.
    New,
    /// Wait 1 durably scheduled and pending.
    W1,
    /// Wait 1 resolved; wait 2 not durable after a refused schedule.
    R1,
    /// Wait 2 durably scheduled and pending.
    W2,
    /// Both waits resolved; the finish batch was refused and is not durable.
    R2,
    /// Finish durable.
    Done,
}

/// One durable boundary of the run, in journal order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Row {
    Scheduled(u16),
    Resolved(u16),
    Finished,
}

/// Which captured timer token is pending.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Pending {
    None,
    First,
    Second,
    /// A token that is neither the first nor the second capture. Never
    /// produced by the model; seeing it means production issued a new token.
    Other,
}

/// A command in the shard FIFO.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Cmd {
    Submit,
    FireFirst,
    FireSecond,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
enum Outcome {
    Accepted,
    InvalidTimerFire,
    /// The shard does not know the run: never submitted, or reopened after
    /// it had already finished.
    /// contract: strict_timer_recovery.rs `Projection::absent`.
    RunNotFound,
    Refused,
    Rejected(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Observation {
    pc: Option<u16>,
    executed: Option<u64>,
    pending: Pending,
    queued: usize,
    rows: Vec<Row>,
    completed: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Step {
    outcome: Outcome,
    observation: Observation,
}

/// `ForgetReopenCharge` is a deliberately wrong model used only to prove the
/// harness detects and reduces a divergence.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Variant {
    Reference,
    ForgetReopenCharge,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct Model {
    phase: Phase,
    /// Steps charged so far. Zero before submission.
    executed: u64,
    queue: Vec<Cmd>,
    /// One-shot refusal of the batch that durably schedules wait 2.
    armed_schedule: bool,
    /// One-shot refusal of the batch that finishes the run.
    armed_finish: bool,
    rows: Vec<Row>,
    /// Whether the current shard tracks the run. Lost on reopen of a finished
    /// run, which is recovered as terminal and never registered.
    known: bool,
}

impl Model {
    fn start() -> Self {
        Self {
            phase: Phase::New,
            executed: 0,
            queue: Vec::new(),
            armed_schedule: false,
            armed_finish: false,
            rows: Vec::new(),
            known: false,
        }
    }

    fn observation(&self) -> Observation {
        // contract: a run that is unknown or terminal has no frame to inspect
        // (strict_timer_recovery.rs `check`, which skips phase 0 progress).
        let (pc, executed) = match (self.known, self.phase) {
            (false, _) | (true, Phase::New | Phase::Done) => (None, None),
            (true, Phase::W1) => (Some(1), Some(self.executed)),
            (true, Phase::R1 | Phase::W2) => (Some(2), Some(self.executed)),
            (true, Phase::R2) => (Some(3), Some(self.executed)),
        };
        let pending = match self.phase {
            Phase::W1 => Pending::First,
            Phase::W2 => Pending::Second,
            Phase::New | Phase::R1 | Phase::R2 | Phase::Done => Pending::None,
        };
        Observation {
            pc,
            executed,
            pending,
            queued: self.queue.len(),
            rows: self.rows.clone(),
            completed: self.rows.contains(&Row::Finished),
        }
    }

    /// Enqueue a delivery. The identity check happens first and is decided by
    /// the current timer; the FIFO bound is checked after it.
    fn fire(&mut self, cmd: Cmd, expected: Phase) -> Outcome {
        if self.phase != expected {
            return self.stale();
        }
        self.push(cmd)
    }

    fn stale(&self) -> Outcome {
        if self.known {
            Outcome::InvalidTimerFire
        } else {
            Outcome::RunNotFound
        }
    }

    fn push(&mut self, cmd: Cmd) -> Outcome {
        if self.queue.len() >= MODEL_QUEUE_CAPACITY {
            return Outcome::Rejected("QueueFull".to_owned());
        }
        self.queue.push(cmd);
        Outcome::Accepted
    }

    /// Dispatch one queued command, or the due wait on an idle tick.
    fn dispatch(&mut self, cmd: Cmd) -> Outcome {
        match cmd {
            Cmd::Submit => {
                if self.phase == Phase::Done {
                    // contract: a terminal run is not active in the shard, so the
                    // duplicate reaches the journal, which refuses a second
                    // admission header (DuplicateEvent). History is unchanged.
                    return Outcome::Rejected("AdmissionHeaderPersistenceFailed".to_owned());
                }
                if self.phase != Phase::New {
                    // contract: an active run rejects a duplicate admission in the
                    // shard before any durable write.
                    return Outcome::Rejected("RunAlreadyExists".to_owned());
                }
                self.rows.push(Row::Scheduled(1));
                self.executed = 2;
                self.phase = Phase::W1;
                self.known = true;
                Outcome::Accepted
            }
            Cmd::FireFirst => {
                if self.phase != Phase::W1 {
                    return self.stale();
                }
                self.rows.push(Row::Resolved(1));
                if self.armed_schedule {
                    // contract: a refused second schedule leaves the first
                    // resolution durable and the run blocked
                    // (strict_timer_dst_reopen_after_refusal, RefuseBatch::Schedule).
                    self.armed_schedule = false;
                    self.phase = Phase::R1;
                    return Outcome::Refused;
                }
                self.rows.push(Row::Scheduled(2));
                self.executed = 3;
                self.phase = Phase::W2;
                Outcome::Accepted
            }
            Cmd::FireSecond => {
                if self.phase != Phase::W2 {
                    return self.stale();
                }
                self.rows.push(Row::Resolved(2));
                if self.armed_finish {
                    // contract: a refused finish leaves both waits resolved and
                    // the run unfinished (strict_timer_recovery.rs, edge XH).
                    self.armed_finish = false;
                    self.phase = Phase::R2;
                    return Outcome::Refused;
                }
                self.rows.push(Row::Finished);
                self.executed = 4;
                self.phase = Phase::Done;
                Outcome::Accepted
            }
        }
    }

    fn reopen(&mut self, variant: Variant) {
        // Process state is lost: queued deliveries and both armed refusals go.
        self.queue.clear();
        self.armed_schedule = false;
        self.armed_finish = false;
        self.known = false;
        match self.phase {
            Phase::New | Phase::Done => {}
            Phase::W1 => self.known = true,
            Phase::W2 => {
                self.known = true;
                if variant == Variant::ForgetReopenCharge {
                    self.executed = 2;
                }
            }
            Phase::R1 => {
                // contract: cold recovery re-schedules wait 2 with the same
                // charge as an uninterrupted run (strict_timer_recovery.rs, edge R2 from G).
                self.rows.push(Row::Scheduled(2));
                self.executed = 3;
                self.phase = Phase::W2;
                self.known = true;
            }
            Phase::R2 => {
                // contract: the recovery tick appends the finish and counts the
                // completion in this owner (strict_timer_recovery.rs, edge R0 from H).
                self.rows.push(Row::Finished);
                self.executed = 4;
                self.phase = Phase::Done;
                self.known = true;
            }
        }
    }

    /// One transition. Returns the expected outcome class and the next state.
    fn step(&self, op: Op, variant: Variant) -> (Outcome, Model) {
        let mut next = self.clone();
        let outcome = match op {
            // Enqueue checks only the FIFO bound; admission is decided when
            // the command is dispatched.
            Op::Submit => next.push(Cmd::Submit),
            Op::Tick => {
                if !next.queue.is_empty() {
                    let cmd = next.queue.remove(0);
                    next.dispatch(cmd)
                } else {
                    // contract: an idle tick resolves a pending wait whose
                    // deadline has passed (drive_one_ready_run). The harness pins
                    // every deadline at the current instant, so the pending wait
                    // is always due.
                    match next.phase {
                        Phase::W1 => next.dispatch(Cmd::FireFirst),
                        Phase::W2 => next.dispatch(Cmd::FireSecond),
                        Phase::New | Phase::R1 | Phase::R2 | Phase::Done => Outcome::Accepted,
                    }
                }
            }
            Op::FireFirst => next.fire(Cmd::FireFirst, Phase::W1),
            Op::FireSecond => next.fire(Cmd::FireSecond, Phase::W2),
            Op::ArmRefusal => {
                next.armed_schedule = true;
                Outcome::Accepted
            }
            Op::ArmFinishRefusal => {
                next.armed_finish = true;
                Outcome::Accepted
            }
            Op::Reopen => {
                next.reopen(variant);
                Outcome::Accepted
            }
        };
        (outcome, next)
    }
}

/// The fault-free suffix step that moves a run towards Done, or `None` when it
/// is done and the queue is empty. Queued commands drain first. A pending wait
/// resolves on an idle tick, and a blocked run is recovered by a cold restart.
fn heal_op(model: &Model) -> Option<Op> {
    if !model.queue.is_empty() {
        return Some(Op::Tick);
    }
    match model.phase {
        Phase::New => Some(Op::Submit),
        Phase::W1 | Phase::W2 => Some(Op::Tick),
        Phase::R1 | Phase::R2 => Some(Op::Reopen),
        Phase::Done => None,
    }
}

/// Fault classes the schedules must exercise.
const FAULT_CLASSES: [&str; 11] = [
    "refused-schedule",
    "refused-finish",
    "reopen-new",
    "reopen-w1",
    "reopen-r1",
    "reopen-w2",
    "reopen-r2",
    "reopen-done",
    "stale-fire",
    "duplicate-queued-fire",
    "fire-after-completion",
];

fn faults_of(state: &Model, op: Op, outcome: &Outcome) -> Vec<&'static str> {
    let mut faults = Vec::new();
    if *outcome == Outcome::Refused {
        match state.phase {
            Phase::W1 => faults.push("refused-schedule"),
            Phase::W2 => faults.push("refused-finish"),
            _ => {}
        }
    }
    if op == Op::Reopen {
        faults.push(match state.phase {
            Phase::New => "reopen-new",
            Phase::W1 => "reopen-w1",
            Phase::R1 => "reopen-r1",
            Phase::W2 => "reopen-w2",
            Phase::R2 => "reopen-r2",
            Phase::Done => "reopen-done",
        });
    }
    let fire_cmd = match op {
        Op::FireFirst => Some(Cmd::FireFirst),
        Op::FireSecond => Some(Cmd::FireSecond),
        _ => None,
    };
    if let Some(cmd) = fire_cmd {
        if matches!(outcome, Outcome::InvalidTimerFire | Outcome::RunNotFound) {
            faults.push("stale-fire");
        }
        if *outcome == Outcome::Accepted && state.queue.contains(&cmd) {
            faults.push("duplicate-queued-fire");
        }
        if state.phase == Phase::Done {
            faults.push("fire-after-completion");
        }
    }
    faults
}

/// Every (state, op, outcome) reachable from the start state, with the fault
/// classes each transition exercises. Breadth-first and finite: the FIFO is
/// bounded and the phases and armed flags are finite.
struct Reachable {
    transitions: std::collections::HashSet<(Model, Op, Outcome)>,
    faults: std::collections::BTreeSet<&'static str>,
}

fn enumerate_reachable() -> Reachable {
    let mut transitions = std::collections::HashSet::new();
    let mut faults = std::collections::BTreeSet::new();
    let mut seen = std::collections::HashSet::new();
    let mut frontier = std::collections::VecDeque::new();
    let start = Model::start();
    seen.insert(start.clone());
    frontier.push_back(start);
    while let Some(state) = frontier.pop_front() {
        for op in ALL_OPS {
            let (outcome, next) = state.step(op, Variant::Reference);
            for fault in faults_of(&state, op, &outcome) {
                faults.insert(fault);
            }
            transitions.insert((state.clone(), op, outcome));
            if seen.insert(next.clone()) {
                frontier.push_back(next);
            }
        }
    }
    Reachable {
        transitions,
        faults,
    }
}

/// Longest schedule the plan builder emits, matching the seeded-schedule bound.
const PLAN_MAX_OPS: usize = 24;

/// Deterministic cover plan: schedules that together execute every reachable
/// (state, op) pair of the reference model. Each schedule is grown greedily
/// from the start state: take an uncovered op where the walk stands, otherwise
/// walk the shortest model path to the nearest state that still has one. The
/// plan depends only on the model, never on a seed.
fn coverage_plan() -> Vec<Vec<Op>> {
    let reachable = enumerate_reachable();
    let mut uncovered: std::collections::HashSet<(Model, Op)> = reachable
        .transitions
        .iter()
        .map(|(state, op, _)| (state.clone(), *op))
        .collect();
    let mut plans = Vec::new();
    while !uncovered.is_empty() {
        let mut current = Model::start();
        let mut ops: Vec<Op> = Vec::new();
        while ops.len() < PLAN_MAX_OPS && !uncovered.is_empty() {
            if let Some(op) = ALL_OPS
                .iter()
                .copied()
                .find(|op| uncovered.contains(&(current.clone(), *op)))
            {
                uncovered.remove(&(current.clone(), op));
                current = current.step(op, Variant::Reference).1;
                ops.push(op);
                continue;
            }
            // Shortest walk to the nearest state with an uncovered op.
            let mut parent: std::collections::HashMap<Model, (Model, Op)> =
                std::collections::HashMap::new();
            let mut frontier = std::collections::VecDeque::new();
            frontier.push_back(current.clone());
            let mut target = None;
            while let Some(state) = frontier.pop_front() {
                if ALL_OPS
                    .iter()
                    .any(|op| uncovered.contains(&(state.clone(), *op)))
                {
                    target = Some(state);
                    break;
                }
                for op in ALL_OPS {
                    let next = state.step(op, Variant::Reference).1;
                    if next != current && !parent.contains_key(&next) {
                        parent.insert(next.clone(), (state.clone(), op));
                        frontier.push_back(next);
                    }
                }
            }
            let Some(mut state) = target else {
                break;
            };
            let mut path = Vec::new();
            while state != current {
                let Some((previous, op)) = parent.get(&state).cloned() else {
                    break;
                };
                path.push(op);
                state = previous;
            }
            path.reverse();
            if ops.len() + path.len() > PLAN_MAX_OPS {
                break;
            }
            for op in path {
                uncovered.remove(&(current.clone(), op));
                current = current.step(op, Variant::Reference).1;
                ops.push(op);
            }
        }
        if ops.is_empty() {
            break;
        }
        plans.push(ops);
    }
    plans
}
