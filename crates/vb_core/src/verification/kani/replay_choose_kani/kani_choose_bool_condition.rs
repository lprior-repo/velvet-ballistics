#![forbid(unsafe_code)]

use super::super::choose_slot;
use crate::ids::{SlotIdx, StepIdx};
use crate::value::{SlotCell, SlotValue, Taint};
use crate::workflow::SlotBranch;

#[kani::proof]
// At most eight states, two cells and one branch, plus the loop exit.
#[kani::unwind(9)]
fn kani_choose_bool_condition() {
    let slot_value: SlotValue = kani::any();
    let step_count = 3 + kani::any::<u16>() % 6;
    let cells = [SlotCell::value(slot_value, Taint::Clean), SlotCell::empty()];
    let mut pc = StepIdx::ZERO;
    let mut executed = 0;
    let cursor = crate::frame::ReplayCursor {
        pc: &mut pc,
        executed: &mut executed,
        step_count,
    };
    let branches = [SlotBranch {
        condition: SlotIdx::new(0),
        target: StepIdx::new(1),
    }];
    let otherwise = Some(StepIdx::new(2));

    let result = choose_slot(cursor, &cells, &branches, otherwise);

    match slot_value {
        SlotValue::Bool(true) => {
            assert_eq!(pc, StepIdx::new(1));
            kani::assert(result.is_ok(), "Bool(true) must produce Ok result");
            kani::cover!(true, "Bool(true) matched branch successfully");
        }
        SlotValue::Bool(false) => {
            assert_eq!(pc, StepIdx::new(2));
            kani::assert(result.is_ok(), "Bool(false) must produce Ok with otherwise");
            kani::cover!(true, "Bool(false) fell through to otherwise");
        }
        _ => {
            kani::assert(result.is_err(), "non-Bool condition must produce Err");
            kani::cover!(true, "non-Bool condition correctly rejected");
        }
    }
}
