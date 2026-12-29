//! Exercise seed application separately from workflow admission. A successful
//! transition here is not permission to resume a workflow-less seed.
use super::*;
use crate::test_assertions::TestResult;
use vb_core::{RunFrame, SlotIdx, SlotValue, StepIdx, StepState, Taint};

#[test]
fn seed_transitions_preserve_pc_suspensions_and_secret_data() -> TestResult {
    let mut frame = RunFrame::new(RunId::new(99), StepIdx::ZERO, 3, 1)?;
    let states = [
        RecoveredStepEntry {
            step: StepIdx::ZERO,
            state: RecoveredStepState::Running,
        },
        RecoveredStepEntry {
            step: StepIdx::new(1),
            state: RecoveredStepState::Waiting,
        },
        RecoveredStepEntry {
            step: StepIdx::new(2),
            state: RecoveredStepState::Asking,
        },
    ];
    let slot = RecoveredSlotEntry {
        slot: SlotIdx::ZERO,
        value: SlotValue::Bool(false),
        taint: Taint::Secret,
    };
    apply_seed_step_states(&mut frame, &states)?;
    apply_seed_slots(&mut frame, &[slot])?;
    apply_seed_pc(&mut frame, StepIdx::new(2))?;
    check_condition!(frame.pc() == StepIdx::new(2));
    check_condition!(frame.step_state(StepIdx::ZERO)? == StepState::Running);
    check_condition!(frame.step_state(StepIdx::new(1))? == StepState::Waiting);
    check_condition!(frame.step_state(StepIdx::new(2))? == StepState::Asking);
    check_condition!(*frame.read_slot(slot.slot)? == slot.value);
    check_condition!(frame.read_taint(slot.slot)? == Taint::Secret);
    Ok(())
}

#[test]
fn seed_transitions_refuse_out_of_bounds_without_moving_pc() -> TestResult {
    let mut frame = RunFrame::new(RunId::new(100), StepIdx::ZERO, 1, 1)?;
    let bad = StepIdx::new(1);
    let state = RecoveredStepEntry {
        step: bad,
        state: RecoveredStepState::Running,
    };
    let slot = RecoveredSlotEntry {
        slot: SlotIdx::new(1),
        value: SlotValue::Null,
        taint: Taint::Clean,
    };
    check_condition!(matches!(apply_seed_step_states(&mut frame, &[state]),
        Err(RecoveryError::ReplayDivergence { step, detail }) if step == bad && detail == "seed step state transition failed"));
    check_condition!(matches!(apply_seed_slots(&mut frame, &[slot]),
        Err(RecoveryError::ReplayDivergence { detail, .. }) if detail == "seed slot write out of bounds"));
    check_condition!(matches!(apply_seed_pc(&mut frame, bad),
        Err(RecoveryError::ReplayDivergence { step, detail }) if step == bad && detail == "seed pc out of bounds"));
    check_condition!(frame.pc() == StepIdx::ZERO);
    Ok(())
}

#[path = "hydration_seed_model.rs"]
mod hydration_seed_model;
