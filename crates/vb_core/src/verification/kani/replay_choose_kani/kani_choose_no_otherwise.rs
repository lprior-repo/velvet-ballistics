#![forbid(unsafe_code)]

use crate::frame::RunFrame;
use crate::ids::{RunId, SlotIdx, StepIdx};
use crate::value::SlotValue;
use crate::workflow::SlotBranch;

use super::super::replay_choose_slot;

#[kani::proof]
#[kani::unwind(16)]
fn kani_choose_no_otherwise() {
    let step_count: u16 = kani::any();
    kani::assume(step_count >= 3 && step_count <= 8);
    let slot_count: u16 = 2;

    let mut run = match RunFrame::new(RunId::new(0), StepIdx::new(0), step_count, slot_count) {
        Ok(frame) => frame,
        Err(_) => {
            kani::cover!(true, "RunFrame creation failed — valid error path");
            return;
        }
    };

    if run
        .write_slot(SlotIdx::new(0), SlotValue::Bool(false))
        .is_err()
    {
        kani::cover!(true, "write_slot failed");
        return;
    }

    let branches = vec![SlotBranch {
        condition: SlotIdx::new(0),
        target: StepIdx::new(1),
    }];

    let otherwise: Option<StepIdx> = None;
    let result = replay_choose_slot(&mut run, &branches, otherwise);

    match &result {
        Ok(_) => {
            kani::cover!(true, "choose_slot succeeded (unexpected but covered)");
        }
        Err(_) => {
            kani::cover!(true, "choose_slot correctly errored with no otherwise");
        }
    }
    kani::assert(
        result.is_err(),
        "all branches false with no otherwise: replay_choose_slot MUST return Internal error",
    );
}
