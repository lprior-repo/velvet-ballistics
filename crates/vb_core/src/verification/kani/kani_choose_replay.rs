#![forbid(unsafe_code)]
use super::{ReplayAction, ReplayError, RunFrame, SlotBranch, SlotValue, StepIdx};
use crate::ids::{RunId, SlotIdx};
use crate::replay::choose::replay_choose_slot;

fn frame() -> RunFrame {
    match RunFrame::new(RunId::new(kani::any()), StepIdx::ZERO, 3, 2) {
        Ok(frame) => frame,
        Err(_) => unreachable!("nonempty three-step frame with entry zero"),
    }
}

fn branch(slot: u16, target: u16) -> SlotBranch {
    SlotBranch {
        condition: SlotIdx::new(slot),
        target: StepIdx::new(target),
    }
}

fn check_success(
    run: &mut RunFrame,
    branches: &[SlotBranch],
    otherwise: Option<StepIdx>,
    expected: StepIdx,
) {
    let result = replay_choose_slot(run, branches, otherwise);
    assert!(matches!(result, Ok(ReplayAction::Continue(target)) if target == expected));
    assert_eq!(run.pc(), expected);
    assert_eq!(run.executed(), 1);
}

// The prefix and suffix repeat a false condition, so two slots suffice
// for any true position in the original 64-branch domain. One exit check.
#[kani::proof]
#[kani::unwind(65)]
fn kani_choose_replay_true_branch() {
    let mut run = frame();
    assert!(
        run.write_slot(SlotIdx::new(0), SlotValue::Bool(false))
            .is_ok()
    );
    assert!(
        run.write_slot(SlotIdx::new(1), SlotValue::Bool(true))
            .is_ok()
    );
    let mut branches = [branch(0, 2); 64];
    let pos = usize::from(kani::any::<u8>() % 64);
    branches[pos] = branch(1, 1);
    check_success(&mut run, &branches, Some(StepIdx::new(2)), StepIdx::new(1));
}

// The fixed slice permits zero through 64 false conditions plus exit.
#[kani::proof]
#[kani::unwind(65)]
fn kani_choose_replay_otherwise_fallback() {
    let mut run = frame();
    assert!(
        run.write_slot(SlotIdx::new(0), SlotValue::Bool(false))
            .is_ok()
    );
    let len = usize::from(kani::any::<u8>() % 65);
    let target = StepIdx::new(kani::any::<u16>() % 3);
    check_success(&mut run, &[branch(0, 1); 64][..len], Some(target), target);
}

// At most 64 false conditions and one exit check.
#[kani::proof]
#[kani::unwind(65)]
fn kani_choose_replay_no_match() {
    let mut run = frame();
    assert!(
        run.write_slot(SlotIdx::new(0), SlotValue::Bool(false))
            .is_ok()
    );
    let len = usize::from(kani::any::<u8>() % 65);
    assert!(matches!(
        replay_choose_slot(&mut run, &[branch(0, 1); 64][..len], None),
        Err(ReplayError::Internal {
            reason: "choose_slot no branch matched and no otherwise"
        })
    ));
    assert_eq!(run.executed(), 0);
}

// The exact error comparison reads 36 bytes plus loop exit.
#[kani::proof]
#[kani::unwind(37)]
fn kani_choose_replay_non_bool_condition() {
    let mut run = frame();
    assert!(
        run.write_slot(SlotIdx::new(0), SlotValue::I64(kani::any()))
            .is_ok()
    );
    assert!(matches!(
        replay_choose_slot(&mut run, &[branch(0, 1)], None),
        Err(ReplayError::Internal {
            reason: "choose_slot condition is not boolean"
        })
    ));
    assert_eq!(run.executed(), 0);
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
    let mut run = frame();
    assert!(
        run.write_slot(SlotIdx::new(0), SlotValue::Bool(false))
            .is_ok()
    );
    let len = usize::from(kani::any::<u8>() % 65);
    let branches = [branch(0, kani::any()); 64];
    check_success(
        &mut run,
        &branches[..len],
        Some(StepIdx::new(2)),
        StepIdx::new(2),
    );
}
