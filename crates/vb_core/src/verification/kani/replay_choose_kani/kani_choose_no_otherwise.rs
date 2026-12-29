#![forbid(unsafe_code)]

use super::super::choose_slot;
use crate::ids::{SlotIdx, StepIdx};
use crate::value::{SlotCell, SlotValue, Taint};
use crate::workflow::SlotBranch;

#[kani::proof]
// At most eight states, two cells and one branch, plus the loop exit.
#[kani::unwind(9)]
fn kani_choose_no_otherwise() {
    // Include a matching branch too, so both outcomes have a reachable cover.
    let matches_branch: bool = kani::any();
    let slot_value = SlotValue::Bool(matches_branch);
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

    let otherwise: Option<StepIdx> = None;
    let result = choose_slot(cursor, &cells, &branches, otherwise);

    match &result {
        Ok(_) => {
            kani::cover!(matches_branch, "true condition succeeds without fallback");
        }
        Err(_) => {
            kani::cover!(true, "choose_slot correctly errored with no otherwise");
        }
    }
    if matches_branch {
        kani::assert(result.is_ok(), "true branch needs no fallback");
        assert_eq!(pc, StepIdx::new(1));
    } else {
        kani::assert(
            result.is_err(),
            "all branches false with no otherwise: replay_choose_slot MUST return Internal error",
        );
    }
}
