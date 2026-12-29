#![forbid(unsafe_code)]
use super::{ReplayError, RunFrame, SlotBranch, SlotValue, StepIdx};
use crate::ids::{RunId, SlotIdx};
use crate::replay::choose::replay_choose_slot;

use crate::replay::choose::{ChoiceError, choose_slot};
use crate::value::{SlotCell, Taint};

fn frame() -> RunFrame {
    match RunFrame::new(RunId::new(kani::any()), StepIdx::ZERO, 3, 2) {
        Ok(frame) => frame,
        Err(_) => unreachable!("nonempty three-step frame with entry zero"),
    }
}

fn cell(value: SlotValue) -> SlotCell {
    SlotCell::value(value, Taint::Clean)
}

fn branch(slot: u16, target: u16) -> SlotBranch {
    SlotBranch {
        condition: SlotIdx::new(slot),
        target: StepIdx::new(target),
    }
}

fn check_success(
    cells: &[SlotCell],
    branches: &[SlotBranch],
    otherwise: Option<StepIdx>,
    expected: StepIdx,
) {
    let mut pc = StepIdx::ZERO;
    let mut executed = 0;
    let cursor = crate::frame::ReplayCursor {
        pc: &mut pc,
        executed: &mut executed,
        step_count: 3,
    };
    let result = choose_slot(cursor, cells, branches, otherwise);
    assert_eq!(result, Ok(expected));
    assert_eq!(pc, expected);
    assert_eq!(executed, 1);
}

fn prefix(branches: &[SlotBranch; 64], len: usize) -> &[SlotBranch] {
    let Some(slice) = branches.get(..len) else {
        unreachable!("length modulo 65 fits the branch fixture")
    };
    slice
}

// The prefix and suffix repeat a false condition, so two slots suffice
// for any true position in the original 64-branch domain. One exit check.
#[kani::proof]
#[kani::unwind(65)]
fn kani_choose_replay_true_branch() {
    let cells = [cell(SlotValue::Bool(false)), cell(SlotValue::Bool(true))];
    let mut branches = [branch(0, 2); 64];
    let pos = usize::from(kani::any::<u8>() % 64);
    branches[pos] = branch(1, 1);
    check_success(&cells, &branches, Some(StepIdx::new(2)), StepIdx::new(1));
}

// The fixed slice permits zero through 64 false conditions plus exit.
#[kani::proof]
#[kani::unwind(65)]
fn kani_choose_replay_otherwise_fallback() {
    let cells = [cell(SlotValue::Bool(false)), SlotCell::empty()];
    let len = usize::from(kani::any::<u8>() % 65);
    let target = StepIdx::new(kani::any::<u16>() % 3);
    check_success(
        &cells,
        prefix(&[branch(0, 1); 64], len),
        Some(target),
        target,
    );
}

// At most 64 false conditions and one exit check.
#[kani::proof]
#[kani::unwind(65)]
fn kani_choose_replay_no_match() {
    let cells = [cell(SlotValue::Bool(false)), SlotCell::empty()];
    let len = usize::from(kani::any::<u8>() % 65);
    let mut pc = StepIdx::ZERO;
    let mut executed = 0;
    let cursor = crate::frame::ReplayCursor {
        pc: &mut pc,
        executed: &mut executed,
        step_count: 3,
    };
    assert!(matches!(
        choose_slot(cursor, &cells, prefix(&[branch(0, 1); 64], len), None),
        Err(ChoiceError::Internal {
            reason: "choose_slot no branch matched and no otherwise"
        })
    ));
    assert_eq!(executed, 0);
}

// The exact error comparison reads 36 bytes plus loop exit.
#[kani::proof]
#[kani::unwind(37)]
fn kani_choose_replay_non_bool_condition() {
    let cells = [cell(SlotValue::I64(kani::any())), SlotCell::empty()];
    let mut pc = StepIdx::ZERO;
    let mut executed = 0;
    let cursor = crate::frame::ReplayCursor {
        pc: &mut pc,
        executed: &mut executed,
        step_count: 3,
    };
    assert!(matches!(
        choose_slot(cursor, &cells, &[branch(0, 1)], None),
        Err(ChoiceError::Internal {
            reason: "choose_slot condition is not boolean"
        })
    ));
    assert_eq!(executed, 0);
}

// Three step states, two slots and one branch, plus exit.
#[kani::proof]
#[kani::unwind(4)]
fn kani_choose_replay_slot_not_available() {
    let mut run = frame();
    let slot = kani::any::<u16>();
    assert!(
        matches!(replay_choose_slot(&mut run, &[branch(slot,1)], Some(StepIdx::ZERO)),
        Err(ReplayError::SlotNotAvailable {slot: missing}) if missing == SlotIdx::new(slot))
    );
    assert_eq!(run.executed(), 0);
}

// Exercise every length through the 64-entry fixture, including empty.
#[kani::proof]
#[kani::unwind(65)]
fn kani_choose_replay_index_safety() {
    let cells = [cell(SlotValue::Bool(false)), SlotCell::empty()];
    let len = usize::from(kani::any::<u8>() % 65);
    let branches = [branch(0, kani::any()); 64];
    check_success(
        &cells,
        prefix(&branches, len),
        Some(StepIdx::new(2)),
        StepIdx::new(2),
    );
}
