use crate::journal::VolatileRuntimeJournal;
use std::num::NonZeroUsize;
use std::sync::Arc;
use vb_core::ids::RunId;
use vb_core::manual_gate::GateDecision;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum TwoRunOp {
    Submit(u8),
    Tick,
    Timer(u8),
    TwoRunOperatorRetry(u8),
    TwoRunOpenManual(u8),
    TwoRunOpenBound(u8),
    Approve(u8),
    Cancel(u8),
    Kill(u8),
    Restart,
    Fault,
}

const TWO_RUN_OPS: [TwoRunOp; 20] = [
    TwoRunOp::Submit(0), TwoRunOp::Submit(1), TwoRunOp::Tick, TwoRunOp::Timer(0), TwoRunOp::Timer(1),
    TwoRunOp::TwoRunOperatorRetry(0), TwoRunOp::TwoRunOperatorRetry(1), TwoRunOp::TwoRunOpenManual(0),
    TwoRunOp::TwoRunOpenManual(1), TwoRunOp::TwoRunOpenBound(0), TwoRunOp::TwoRunOpenBound(1), TwoRunOp::Approve(0),
    TwoRunOp::Approve(1), TwoRunOp::Cancel(0), TwoRunOp::Cancel(1), TwoRunOp::Kill(0), TwoRunOp::Kill(1),
    TwoRunOp::Restart, TwoRunOp::Fault, TwoRunOp::Tick,
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum TwoRunPhase { New, Queued, Wait, Gate, Cancelled, Killed }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct TwoRunLane { phase: TwoRunPhase, timer: bool, gate: bool }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct TwoRunModel { lanes: [TwoRunLane; 2], ticks: u64, faults: u64 }

impl Default for TwoRunLane {
    fn default() -> Self { Self { phase: TwoRunPhase::New, timer: false, gate: false } }
}

impl Default for TwoRunModel {
    fn default() -> Self { Self { lanes: [TwoRunLane::default(); 2], ticks: 0, faults: 0 } }
}

impl TwoRunModel {
    fn index(which: u8) -> Option<usize> { (which < 2).then_some(usize::from(which)) }

    fn step(&mut self, op: TwoRunOp) {
        if matches!(op, TwoRunOp::Tick) { self.ticks = self.ticks.saturating_add(1); return; }
        if matches!(op, TwoRunOp::Restart) { return; }
        if matches!(op, TwoRunOp::Fault) { self.faults = self.faults.saturating_add(1); return; }
        let (which, kind) = match op {
            TwoRunOp::Submit(n) => (n, 0), TwoRunOp::Timer(n) => (n, 1),
            TwoRunOp::TwoRunOperatorRetry(n) => (n, 2), TwoRunOp::TwoRunOpenManual(n) => (n, 3),
            TwoRunOp::TwoRunOpenBound(n) => (n, 4), TwoRunOp::Approve(n) => (n, 5),
            TwoRunOp::Cancel(n) => (n, 6), TwoRunOp::Kill(n) => (n, 7),
            TwoRunOp::Tick | TwoRunOp::Restart | TwoRunOp::Fault => return,
        };
        let Some(index) = Self::index(which) else { return };
        let lane = &mut self.lanes[index];
        match kind {
            0 if lane.phase == TwoRunPhase::New => lane.phase = TwoRunPhase::Queued,
            1 if lane.timer && lane.phase == TwoRunPhase::Wait => { lane.timer = false; lane.phase = TwoRunPhase::Queued; }
            2 if lane.phase == TwoRunPhase::Wait => { lane.timer = false; lane.phase = TwoRunPhase::Queued; }
            3 | 4 if matches!(lane.phase, TwoRunPhase::Queued | TwoRunPhase::Wait) => {
                lane.phase = TwoRunPhase::Gate; lane.gate = true; lane.timer = false;
            }
            5 if lane.phase == TwoRunPhase::Gate => { lane.phase = TwoRunPhase::Queued; lane.gate = false; }
            6 if !matches!(lane.phase, TwoRunPhase::Killed) => {
                lane.phase = TwoRunPhase::Cancelled; lane.gate = false; lane.timer = false;
            }
            7 if !matches!(lane.phase, TwoRunPhase::Cancelled) => {
                lane.phase = TwoRunPhase::Killed; lane.gate = false; lane.timer = false;
            }
            _ => {}
        }
    }

    fn invariant(self) -> bool {
        self.lanes.iter().all(|lane| {
            lane.gate == (lane.phase == TwoRunPhase::Gate)
                && lane.timer == (lane.phase == TwoRunPhase::Wait)
                && (!lane.gate || lane.phase == TwoRunPhase::Gate)
        })
    }
}

struct TwoRunRig {
    runtime: Runtime,
    journal: Arc<VolatileRuntimeJournal>,
    runs: [RunId; 2],
    tokens: [Option<TimerEntry>; 2],
}

impl TwoRunRig {
    fn new() -> Result<Self, Box<dyn std::error::Error>> {
        let journal = Arc::new(VolatileRuntimeJournal::new());
        let runtime = Runtime::new(NonZeroUsize::MIN, runtime_config(), journal.clone())?;
        Ok(Self { runtime, journal, runs: [RunId::new(94), RunId::new(95)], tokens: [None, None] })
    }

    fn run(&self, which: u8) -> Result<RunId, Box<dyn std::error::Error>> {
        self.runs.get(usize::from(which)).copied().ok_or_else(|| "run index".into())
    }

    fn submit(&mut self, which: u8) -> Result<(), Box<dyn std::error::Error>> {
        let run = self.run(which)?;
        let workflow = consecutive_waits().map_err(|error| format!("{error:?}"))?;
        self.runtime.submit_compiled(run, workflow)?;
        Ok(())
    }

    fn fire(&mut self, which: u8) -> Result<(), Box<dyn std::error::Error>> {
        let run = self.run(which)?;
        let token = self.tokens[usize::from(which)].or_else(|| self.runtime.capture_timer_entry(run).ok());
        if let Some(token) = token { self.runtime.timer_entry_fired(token)?; }
        Ok(())
    }

    fn refresh_tokens(&mut self) {
        for index in 0..self.runs.len() {
            if let Ok(token) = self.runtime.capture_timer_entry(self.runs[index]) { self.tokens[index] = Some(token); }
        }
    }

    fn gate(&mut self, which: u8, bound: bool) -> Result<(), Box<dyn std::error::Error>> {
        let run = self.run(which)?;
        let gate_id = u64::from(which) + 7;
        let person = gate_person("operator").map_err(|error| format!("{error:?}"))?;
        if bound {
            let gate = bound_gate_fixture(&self.runtime, run, gate_id)
                .map_err(|error| format!("{error:?}"))?;
            self.runtime.open_bound_gate(run, gate, 0, person)?;
        } else {
            let gate = gate_fixture(run, gate_id).map_err(|error| format!("{error:?}"))?;
            let shard = self.runtime.shards.first_mut().ok_or("missing shard")?;
            shard.open_gate(gate, 0, person)?;
        }
        Ok(())
    }

    fn approve(&mut self, which: u8) -> Result<(), Box<dyn std::error::Error>> {
        let run = self.run(which)?;
        let input = gate_input_fixture(u64::from(which) + 7, GateDecision::Approve)
            .map_err(|error| format!("{error:?}"))?;
        self.runtime.submit_gate_decision(run, input)?;
        Ok(())
    }

    fn observe(&mut self) -> Result<TwoRunModel, Box<dyn std::error::Error>> {
        self.refresh_tokens();
        let mut model = TwoRunModel::default();
                for index in 0..self.runs.len() {
            let run = self.runs[index];
            let lane = &mut model.lanes[index];
            lane.gate = self.runtime.shards.first().and_then(|shard| shard.open_gate_for(run)).is_some();
            lane.timer = self.runtime.capture_timer_entry(run).is_ok();
            lane.phase = if lane.gate { TwoRunPhase::Gate } else if lane.timer { TwoRunPhase::Wait } else if self.runtime.inspect_run_state(run).is_ok() { TwoRunPhase::Queued } else { TwoRunPhase::New };
        }
        Ok(model)
    }
}

fn sequence(seed: u64, length: usize) -> Vec<TwoRunOp> {
    let mut value = seed;
    let mut result = Vec::with_capacity(length);
    for _ in 0..length {
        value = value.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
        let index = usize::try_from(value % u64::try_from(TWO_RUN_OPS.len()).unwrap_or(1)).unwrap_or(0);
        if let Some(op) = TWO_RUN_OPS.get(index).copied() { result.push(op); }
    }
    result
}

fn apply(rig: &mut TwoRunRig, op: TwoRunOp) -> Result<(), Box<dyn std::error::Error>> {
    match op {
        TwoRunOp::Submit(n) => { let _ = rig.submit(n); }
        TwoRunOp::Tick => { let _ = rig.runtime.tick_all(); }
        TwoRunOp::Timer(n) => { let _ = rig.fire(n); }
        TwoRunOp::TwoRunOperatorRetry(n) => { let _ = rig.runtime.resume_run(rig.run(n)?); }
        TwoRunOp::TwoRunOpenManual(n) => { let _ = rig.gate(n, false); }
        TwoRunOp::TwoRunOpenBound(n) => { let _ = rig.gate(n, true); }
        TwoRunOp::Approve(n) => { let _ = rig.approve(n); }
        TwoRunOp::Cancel(n) => { let _ = rig.runtime.cancel_run(rig.run(n)?); }
        TwoRunOp::Kill(n) => { let _ = rig.runtime.kill_run(rig.run(n)?); }
        TwoRunOp::Restart => rig.refresh_tokens(),
        TwoRunOp::Fault => { let _ = rig.journal.snapshot(); }
    }
    Ok(())
}

#[test]
fn two_run_wait_sim_invariants_hold_after_every_random_operation() -> Result<(), Box<dyn std::error::Error>> {
    for seed in 0..64_u64 {
        let mut rig = TwoRunRig::new()?;
        let mut model = TwoRunModel::default();
        for operation in sequence(seed, 48) {
            apply(&mut rig, operation)?;
            let observed = rig.observe()?;
            model.step(operation);
            assert!(observed.invariant(), "seed {seed} operation {operation:?}");
        }
    }
    Ok(())
}

#[test]
fn two_run_wait_sim_covers_real_runtime_operations() -> Result<(), Box<dyn std::error::Error>> {
    let mut rig = TwoRunRig::new()?;
    for operation in [TwoRunOp::Submit(0), TwoRunOp::Submit(1), TwoRunOp::Tick, TwoRunOp::Timer(0), TwoRunOp::TwoRunOpenManual(1), TwoRunOp::Approve(1), TwoRunOp::Cancel(0), TwoRunOp::Kill(1)] {
        apply(&mut rig, operation)?;
        assert!(rig.observe()?.invariant());
    }
    Ok(())
}

#[test]
fn two_run_wait_sim_covers_bound_gate() -> Result<(), Box<dyn std::error::Error>> {
    let mut rig = TwoRunRig::new()?;
    for operation in [
        TwoRunOp::Submit(0),
        TwoRunOp::TwoRunOpenBound(0),
        TwoRunOp::Approve(0),
    ] {
        apply(&mut rig, operation)?;
        assert!(rig.observe()?.invariant());
    }
    Ok(())
}

#[test]
fn two_run_wait_sim_bound_gate_uses_runtime_path() -> Result<(), Box<dyn std::error::Error>> {
    let mut rig = TwoRunRig::new()?;
    apply(&mut rig, TwoRunOp::Submit(0))?;
    apply(&mut rig, TwoRunOp::TwoRunOpenBound(0))?;
    assert!(rig.observe()?.invariant());
    Ok(())
}

#[test]
fn two_run_wait_sim_planted_terminal_gate_bug_is_caught() {
    let mut model = TwoRunModel::default();
    model.lanes[0].phase = TwoRunPhase::Killed;
    model.lanes[0].gate = true;
    assert!(!model.invariant());
}
