#![forbid(unsafe_code)]

use crate::frame::RunFrame;
use crate::ids::{RunId, SlotIdx, StepIdx};
use crate::value::SlotValue;
use crate::workflow::SlotBranch;

use super::super::replay_choose_slot;

#[kani::proof]
// At most eight states, two cells and one branch, plus the loop exit.
#[kani::unwind(9)]
fn kani_choose_bool_condition() {
    let slot_value: SlotValue = kani::any();
    let step_count = 3 + kani::any::<u16>() % 6;
    let slot_count: u16 = 2;

    let mut run = match RunFrame::new(RunId::new(0), StepIdx::new(0), step_count, slot_count) {
        Ok(frame) => frame,
        Err(_) => panic!("valid frame dimensions rejected"),
    };
    assert!(run.write_slot(SlotIdx::new(0), slot_value).is_ok());

    let branches = [SlotBranch {
        condition: SlotIdx::new(0),
        target: StepIdx::new(1),
    }];
    let otherwise = Some(StepIdx::new(2));

    let result = replay_choose_slot(&mut run, &branches, otherwise);

    match slot_value {
        SlotValue::Bool(true) => {
            assert_eq!(run.pc(), StepIdx::new(1));
            kani::assert(result.is_ok(), "Bool(true) must produce Ok result");
            kani::cover!(true, "Bool(true) matched branch successfully");
        }
        SlotValue::Bool(false) => {
            assert_eq!(run.pc(), StepIdx::new(2));
            kani::assert(result.is_ok(), "Bool(false) must produce Ok with otherwise");
            kani::cover!(true, "Bool(false) fell through to otherwise");
        }
        _ => {
            kani::assert(result.is_err(), "non-Bool condition must produce Err");
            kani::cover!(true, "non-Bool condition correctly rejected");
        }
    }
}
