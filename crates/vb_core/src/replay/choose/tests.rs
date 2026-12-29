use super::*;
use crate::frame::RunFrame;
use crate::ids::{RunId, SlotIdx, StepIdx};
use crate::value::SlotValue;
use crate::workflow::SlotBranch;

fn make_frame(slot_count: u16) -> Result<RunFrame, crate::CoreError> {
    RunFrame::new(RunId::new(1), StepIdx::new(0), 5, slot_count)
}

#[test]
fn choose_slot_full_scan_and_counter_boundary() -> Result<(), Box<dyn std::error::Error>> {
    let mut initial = make_frame(2)?;
    initial.write_slot(SlotIdx::new(0), SlotValue::Bool(false))?;
    initial.write_slot(SlotIdx::new(1), SlotValue::Bool(true))?;
    let miss = SlotBranch {
        condition: SlotIdx::new(0),
        target: StepIdx::new(99),
    };
    let hit = SlotBranch {
        condition: SlotIdx::new(1),
        target: StepIdx::new(1),
    };
    let fallback = StepIdx::new(2);
    for position in 0..64 {
        let mut branches = [miss; 64];
        let entry = branches.get_mut(position).ok_or("missing branch")?;
        *entry = hit;
        let mut run = initial.clone();
        let result = replay_choose_slot(&mut run, &branches, Some(fallback));
        check_condition!(
            matches!(result, Ok(ReplayAction::Continue(target)) if target == hit.target),
            "wrong true branch"
        );
        check_assert_eq!(run.pc(), hit.target);
        check_assert_eq!(run.executed(), 1);
    }
    initial.charge_executed(u64::MAX)?;
    let result = replay_choose_slot(&mut initial, &[miss; 64], Some(fallback));
    check_condition!(
        matches!(
            result,
            Err(ReplayError::Internal {
                reason: "executed counter overflow"
            })
        ),
        "expected execution overflow"
    );
    check_assert_eq!(initial.pc(), fallback);
    check_assert_eq!(initial.executed(), u64::MAX);
    Ok(())
}

#[test]
fn choose_slot_true_branch_advances_pc() -> Result<(), Box<dyn std::error::Error>> {
    let mut run = make_frame(2)?;
    run.write_slot(SlotIdx::new(0), SlotValue::Bool(true))
        .map_err(|error| format!("write slot: {error:?}"))?;
    let branches = [SlotBranch {
        condition: SlotIdx::new(0),
        target: StepIdx::new(2),
    }];
    let result = replay_choose_slot(&mut run, &branches, Some(StepIdx::new(3)));
    check_condition!(
        matches!(result, Ok(ReplayAction::Continue(s)) if s == StepIdx::new(2)),
        "expected Continue(2)"
    );
    check_assert_eq!(run.pc(), StepIdx::new(2));
    Ok(())
}

#[test]
fn choose_slot_false_branch_falls_through_to_otherwise()
-> Result<(), Box<dyn std::error::Error>> {
    let mut run = make_frame(2)?;
    run.write_slot(SlotIdx::new(0), SlotValue::Bool(false))
        .map_err(|error| format!("write slot: {error:?}"))?;
    let branches = [SlotBranch {
        condition: SlotIdx::new(0),
        target: StepIdx::new(2),
    }];
    let result = replay_choose_slot(&mut run, &branches, Some(StepIdx::new(3)));
    check_condition!(
        matches!(result, Ok(ReplayAction::Continue(s)) if s == StepIdx::new(3)),
        "expected Continue(3)"
    );
    check_assert_eq!(run.pc(), StepIdx::new(3));
    Ok(())
}

#[test]
fn choose_slot_out_of_bounds_slot_returns_slot_not_available()
-> Result<(), Box<dyn std::error::Error>> {
    let mut run = make_frame(1)?;
    let branches = [SlotBranch {
        condition: SlotIdx::new(5),
        target: StepIdx::new(2),
    }];
    let result = replay_choose_slot(&mut run, &branches, Some(StepIdx::new(3)));
    check_condition!(
        matches!(result, Err(ReplayError::SlotNotAvailable { slot }) if slot == SlotIdx::new(5)),
        "expected SlotNotAvailable(5)"
    );
    Ok(())
}

#[test]
fn choose_slot_uninitialized_slot_returns_slot_not_available()
-> Result<(), Box<dyn std::error::Error>> {
    let mut run = make_frame(2)?;
    let branches = [SlotBranch {
        condition: SlotIdx::new(0),
        target: StepIdx::new(2),
    }];
    let result = replay_choose_slot(&mut run, &branches, Some(StepIdx::new(3)));
    check_condition!(
        matches!(result, Err(ReplayError::SlotNotAvailable { slot }) if slot == SlotIdx::new(0)),
        "expected SlotNotAvailable(0)"
    );
    Ok(())
}

#[test]
fn choose_slot_non_boolean_condition_returns_internal_error()
-> Result<(), Box<dyn std::error::Error>> {
    let mut run = make_frame(2)?;
    run.write_slot(SlotIdx::new(0), SlotValue::I64(42))
        .map_err(|error| format!("write slot: {error:?}"))?;
    let branches = [SlotBranch {
        condition: SlotIdx::new(0),
        target: StepIdx::new(2),
    }];
    let result = replay_choose_slot(&mut run, &branches, Some(StepIdx::new(3)));
    check_condition!(
        matches!(
            result,
            Err(ReplayError::Internal { reason }) if reason == "choose_slot condition is not boolean"
        ),
        "expected Internal(non-bool)"
    );
    Ok(())
}

#[test]
fn choose_slot_no_otherwise_and_all_false_returns_internal_error()
-> Result<(), Box<dyn std::error::Error>> {
    let mut run = make_frame(2)?;
    run.write_slot(SlotIdx::new(0), SlotValue::Bool(false))
        .map_err(|error| format!("write slot: {error:?}"))?;
    let branches = [SlotBranch {
        condition: SlotIdx::new(0),
        target: StepIdx::new(2),
    }];
    let result = replay_choose_slot(&mut run, &branches, None);
    check_condition!(
        matches!(
            result,
            Err(ReplayError::Internal { reason }) if reason == "choose_slot no branch matched and no otherwise"
        ),
        "expected Internal(no otherwise)"
    );
    Ok(())
}

#[test]
fn choose_slot_set_pc_failure_yields_typed_step_not_found()
-> Result<(), Box<dyn std::error::Error>> {
    let mut run = make_frame(1)?;
    run.write_slot(SlotIdx::new(0), SlotValue::Bool(true))
        .map_err(|error| format!("write slot: {error:?}"))?;
    let branches = [SlotBranch {
        condition: SlotIdx::new(0),
        target: StepIdx::new(99),
    }];
    let result = replay_choose_slot(&mut run, &branches, Some(StepIdx::new(3)));
    check_condition!(
        matches!(
            result,
            Err(ReplayError::StepNotFound { step }) if step == StepIdx::new(99)
        ),
        "CE-004: out-of-bounds choose target must surface as typed StepNotFound"
    );
    Ok(())
}
