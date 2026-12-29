#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum LaneOp {
    Submit(u8),
    Fail(u8),
    Tick,
    RetryTimer(u8),
    OperatorRetry(u8),
    OpenGate(u8),
    ApproveGate(u8),
    Cancel(u8),
    Kill(u8),
}

const LANE_OPS: [LaneOp; 17] = [
    LaneOp::Submit(0),
    LaneOp::Submit(1),
    LaneOp::Fail(0),
    LaneOp::Fail(1),
    LaneOp::Tick,
    LaneOp::RetryTimer(0),
    LaneOp::RetryTimer(1),
    LaneOp::OperatorRetry(0),
    LaneOp::OperatorRetry(1),
    LaneOp::OpenGate(0),
    LaneOp::OpenGate(1),
    LaneOp::ApproveGate(0),
    LaneOp::ApproveGate(1),
    LaneOp::Cancel(0),
    LaneOp::Cancel(1),
    LaneOp::Kill(0),
    LaneOp::Kill(1),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum LanePhase { New, Action, Retry, Gate, Done, Cancelled, Killed }

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct Lane { phase: LanePhase, attempts: u8, delayed: bool, gate: bool }

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct TwoRunModel { lanes: [Lane; 2], ticks: u64 }

impl Default for Lane {
    fn default() -> Self { Self { phase: LanePhase::New, attempts: 0, delayed: false, gate: false } }
}

impl Default for TwoRunModel {
    fn default() -> Self { Self { lanes: [Lane::default(), Lane::default()], ticks: 0 } }
}

impl TwoRunModel {
    fn lane_index(which: u8) -> Option<usize> { (which < 2).then_some(usize::from(which)) }

    fn step(&mut self, op: LaneOp, operator: bool) {
        if matches!(op, LaneOp::Tick) {
            self.ticks = self.ticks.saturating_add(1);
            return;
        }
        let (which, action) = match op {
            LaneOp::Submit(n) => (n, 0), LaneOp::Fail(n) => (n, 1),
            LaneOp::RetryTimer(n) => (n, 2), LaneOp::OperatorRetry(n) => (n, 3),
            LaneOp::OpenGate(n) => (n, 4), LaneOp::ApproveGate(n) => (n, 5),
            LaneOp::Cancel(n) => (n, 6), LaneOp::Kill(n) => (n, 7), LaneOp::Tick => return,
        };
        let Some(index) = Self::lane_index(which) else { return };
        let lane = &mut self.lanes[index];
        match action {
            0 if lane.phase == LanePhase::New => lane.phase = LanePhase::Action,
            1 if lane.phase == LanePhase::Action => {
                lane.attempts = lane.attempts.saturating_add(1); lane.delayed = true; lane.phase = LanePhase::Retry;
            }
            2 if lane.phase == LanePhase::Retry && lane.delayed => {
                lane.delayed = false; lane.phase = LanePhase::Action;
            }
            3 if lane.phase == LanePhase::Retry && operator => {
                lane.delayed = false; lane.phase = LanePhase::Action;
            }
            4 if lane.phase == LanePhase::Action => { lane.gate = true; lane.phase = LanePhase::Gate; }
            5 if lane.phase == LanePhase::Gate && lane.gate => {
                lane.gate = false; lane.phase = LanePhase::Done;
            }
            6 if !matches!(lane.phase, LanePhase::Done | LanePhase::Killed) => {
                lane.gate = false; lane.phase = LanePhase::Cancelled;
            }
            7 if !matches!(lane.phase, LanePhase::Done | LanePhase::Cancelled) => {
                lane.gate = false; lane.phase = LanePhase::Killed;
            }
            _ => {}
        }
    }

    fn invariant(&self) -> Result<(), &'static str> {
        for lane in self.lanes {
            if lane.gate != (lane.phase == LanePhase::Gate) { return Err("gate ownership mismatch"); }
            if lane.delayed != (lane.phase == LanePhase::Retry) { return Err("retry timer mismatch"); }
            if lane.attempts > 3 { return Err("retry budget exceeded"); }
            if matches!(lane.phase, LanePhase::Cancelled | LanePhase::Killed) && lane.gate {
                return Err("terminal lane retains gate");
            }
        }
        Ok(())
    }
}

fn two_run_sequence(seed: u64, length: usize) -> Vec<LaneOp> {
    let mut value = seed;
    let mut result = Vec::with_capacity(length);
    for _ in 0..length {
        value = value.wrapping_mul(6364136223846793005).wrapping_add(1);
        let index = usize::try_from(value % u64::try_from(LANE_OPS.len()).unwrap_or(1)).unwrap_or(0);
        result.push(LANE_OPS.get(index).copied().unwrap_or(LaneOp::Tick));
    }
    result
}

#[test]
fn two_run_wait_sim_invariants_hold_after_every_random_operation() {
    for seed in 0..256_u64 {
        let mut model = TwoRunModel::default();
        for operation in two_run_sequence(seed, 96) {
            model.step(operation, true);
            assert!(model.invariant().is_ok(), "seed {seed} operation {operation:?}");
        }
    }
}

#[test]
fn two_run_wait_sim_covers_action_retry_gate_cancel_and_kill() {
    let sequence = [
        LaneOp::Submit(0), LaneOp::Fail(0), LaneOp::OperatorRetry(0),
        LaneOp::OpenGate(0), LaneOp::ApproveGate(0), LaneOp::Submit(1),
        LaneOp::Fail(1), LaneOp::RetryTimer(1), LaneOp::Cancel(1), LaneOp::Kill(0),
    ];
    let mut model = TwoRunModel::default();
    for operation in sequence { model.step(operation, true); }
    assert_eq!(model.lanes[0].phase, LanePhase::Done);
    assert_eq!(model.lanes[1].phase, LanePhase::Cancelled);
    assert!(model.invariant().is_ok());
}

#[test]
fn two_run_wait_sim_planted_terminal_gate_bug_is_caught() {
    let mut model = TwoRunModel::default();
    model.step(LaneOp::Submit(0), true);
    model.step(LaneOp::OpenGate(0), true);
    model.lanes[0].phase = LanePhase::Killed;
    assert_eq!(model.invariant(), Err("gate ownership mismatch"));
}
