#![cfg(kani)]
#![forbid(unsafe_code)]

use crate::engine::StepBudget;
use crate::frame::{RunFrame, StepState};
use crate::ids::{RunId, StepIdx};

#[derive(Clone, Copy)]
struct WorkflowShape {
    entry_raw: u16,
    node_count: u16,
    slot_count: u16,
    resource_max_steps: u64,
    resource_tick_budget: u64,
}

impl kani::Arbitrary for WorkflowShape {
    fn any() -> Self {
        let node_count: u16 = kani::any();
        kani::assume((1..=2).contains(&node_count));
        let entry_raw: u16 = kani::any();
        kani::assume(entry_raw < node_count);
        let slot_count: u16 = kani::any();
        kani::assume(slot_count <= 2);
        Self {
            entry_raw,
            node_count,
            slot_count,
            resource_max_steps: kani::any(),
            resource_tick_budget: kani::any(),
        }
    }
}

#[derive(Clone, Copy)]
struct FrameShape {
    run_id: RunId,
    first_step: StepIdx,
    step_count: u16,
    slot_count: u16,
}

impl kani::Arbitrary for FrameShape {
    fn any() -> Self {
        let step_count: u16 = kani::any();
        kani::assume((1..=2).contains(&step_count));
        let first_step_raw: u16 = kani::any();
        kani::assume(first_step_raw < step_count);
        let slot_count: u16 = kani::any();
        kani::assume(slot_count <= 2);
        Self {
            run_id: RunId::new(kani::any()),
            first_step: StepIdx::new(first_step_raw),
            step_count,
            slot_count,
        }
    }
}

fn checked_step_state(frame: &RunFrame, step: StepIdx) -> StepState {
    match frame.step_state(step) {
        Ok(state) => state,
        Err(_) => {
            kani::assert(false, "generated step index remains valid");
            StepState::Pending
        }
    }
}

fn verify_budget_and_frame(
    run: &RunFrame,
    first_step: StepIdx,
    clamped_tick_budget: StepBudget,
    clamped_max_steps: StepBudget,
) {
    let before_pc = run.pc();
    let before_executed = run.executed();
    let before_step_count = run.step_count();
    let before_slot_count = run.slot_count();
    let before_max_parallel = run.max_parallel_in_flight();
    let before_parallel = run.parallel_in_flight();
    let before_first_step = checked_step_state(run, first_step);

    let mut budget = StepBudget::new(0);
    let result = budget.try_take();

    kani::assert(result == Ok(false), "zero budget reports exhaustion");
    kani::assert(budget.remaining() == 0, "zero budget remains zero");
    kani::assert(
        clamped_tick_budget.remaining() <= StepBudget::MAX.remaining(),
        "tick budget generator clamps",
    );
    kani::assert(
        clamped_max_steps.remaining() <= StepBudget::MAX.remaining(),
        "max steps generator clamps",
    );
    kani::assert(run.pc() == before_pc, "actual pc is preserved");
    kani::assert(
        run.executed() == before_executed,
        "actual execution count is preserved",
    );
    kani::assert(
        run.step_count() == before_step_count,
        "actual step count is preserved",
    );
    kani::assert(
        run.slot_count() == before_slot_count,
        "actual slot count is preserved",
    );
    kani::assert(
        run.max_parallel_in_flight() == before_max_parallel,
        "actual max parallel accounting is preserved",
    );
    kani::assert(
        run.parallel_in_flight() == before_parallel,
        "actual parallel accounting is preserved",
    );
    kani::assert(
        checked_step_state(run, first_step) == before_first_step,
        "actual entry step state is preserved",
    );
}

#[kani::proof]
// RunFrame initializes at most 2 entries per array, plus loop exit.
#[kani::unwind(3)]
fn kani_step_budget_try_take_arbitrary() {
    let workflow: WorkflowShape = kani::any();
    // Split before allocating a frame. CBMC otherwise has to encode symbolic
    // allocation lengths. Keep the full input domain and reject missed shapes.
    match (workflow.node_count, workflow.entry_raw, workflow.slot_count) {
        (1, 0, 0) => check_shape::<1, 0, 0>(workflow),
        (1, 0, 1) => check_shape::<1, 0, 1>(workflow),
        (1, 0, 2) => check_shape::<1, 0, 2>(workflow),
        (2, 0, 0) => check_shape::<2, 0, 0>(workflow),
        (2, 0, 1) => check_shape::<2, 0, 1>(workflow),
        (2, 0, 2) => check_shape::<2, 0, 2>(workflow),
        (2, 1, 0) => check_shape::<2, 1, 0>(workflow),
        (2, 1, 1) => check_shape::<2, 1, 1>(workflow),
        (2, 1, 2) => check_shape::<2, 1, 2>(workflow),
        _ => kani::assert(false, "every generated frame shape is covered"),
    }
}

fn partition<const NODE: u16, const ENTRY: u16, const SLOTS: u16>() {
    let workflow: WorkflowShape = kani::any();
    kani::assume(workflow.node_count == NODE);
    kani::assume(workflow.entry_raw == ENTRY);
    kani::assume(workflow.slot_count == SLOTS);

    check_shape::<NODE, ENTRY, SLOTS>(workflow);
}

fn check_shape<const NODE: u16, const ENTRY: u16, const SLOTS: u16>(workflow: WorkflowShape) {
    kani::assert(
        (NODE, ENTRY, SLOTS) == (workflow.node_count, workflow.entry_raw, workflow.slot_count),
        "the concrete frame uses exactly the generated shape",
    );
    let shape = FrameShape {
        run_id: RunId::new(kani::any()),
        first_step: StepIdx::new(ENTRY),
        step_count: NODE,
        slot_count: SLOTS,
    };

    let clamped_tick_budget = StepBudget::new(workflow.resource_tick_budget);
    let clamped_max_steps = StepBudget::new(workflow.resource_max_steps);

    let run = match RunFrame::new(
        shape.run_id,
        shape.first_step,
        shape.step_count,
        shape.slot_count,
    ) {
        Ok(value) => value,
        Err(_) => {
            kani::assert(false, "generated run frame shape must be valid");
            return;
        }
    };

    kani::assert(
        (run.step_count(), run.pc().get(), run.slot_count())
            == (workflow.node_count, workflow.entry_raw, workflow.slot_count),
        "constructed frame preserves the generated step count, entry and slot count",
    );
    verify_budget_and_frame(
        &run,
        shape.first_step,
        clamped_tick_budget,
        clamped_max_steps,
    );
}

#[kani::proof]
// RunFrame initializes at most 1 entries per array, plus loop exit.
#[kani::unwind(2)]
fn partition_1_0_0() {
    partition::<1, 0, 0>();
}

#[kani::proof]
// RunFrame initializes at most 1 entries per array, plus loop exit.
#[kani::unwind(2)]
fn partition_1_0_1() {
    partition::<1, 0, 1>();
}

#[kani::proof]
// RunFrame initializes at most 2 entries per array, plus loop exit.
#[kani::unwind(3)]
fn partition_1_0_2() {
    partition::<1, 0, 2>();
}

#[kani::proof]
// RunFrame initializes at most 2 entries per array, plus loop exit.
#[kani::unwind(3)]
fn partition_2_0_0() {
    partition::<2, 0, 0>();
}

#[kani::proof]
// RunFrame initializes at most 2 entries per array, plus loop exit.
#[kani::unwind(3)]
fn partition_2_0_1() {
    partition::<2, 0, 1>();
}

#[kani::proof]
// RunFrame initializes at most 2 entries per array, plus loop exit.
#[kani::unwind(3)]
fn partition_2_0_2() {
    partition::<2, 0, 2>();
}

#[kani::proof]
// RunFrame initializes at most 2 entries per array, plus loop exit.
#[kani::unwind(3)]
fn partition_2_1_0() {
    partition::<2, 1, 0>();
}

#[kani::proof]
// RunFrame initializes at most 2 entries per array, plus loop exit.
#[kani::unwind(3)]
fn partition_2_1_1() {
    partition::<2, 1, 1>();
}

#[kani::proof]
// RunFrame initializes at most 2 entries per array, plus loop exit.
#[kani::unwind(3)]
fn partition_2_1_2() {
    partition::<2, 1, 2>();
}
