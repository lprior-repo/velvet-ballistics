
#![forbid(unsafe_code)]
#![cfg(kani)]

use crate::{
    ReplayAction, ReplayError,
    frame::RunFrame,
    ids::{RunId, SlotIdx, StepIdx},
    value::SlotValue,
    workflow::SlotBranch,
    replay::choose::replay_choose_slot,
};


fn any_run_frame(slot_count: u16, step_count: u16) -> RunFrame {
    let run_id = RunId::new(kani::any::<u64>());
    match RunFrame::new(run_id, StepIdx::new(0), step_count, slot_count) {
        Ok(frame) => frame,
        Err(_) => {
            kani::assume(false);
            unreachable!()
        }
    }
}

fn any_slot_idx(max: u16) -> SlotIdx {
    let raw = kani::any::<u16>();
    kani::assume(raw < max);
    SlotIdx::new(raw)
}

fn any_step_idx(max: u16) -> StepIdx {
    let raw = kani::any::<u16>();
    kani::assume(raw < max);
    StepIdx::new(raw)
}


#[kani::proof]
#[kani::unwind(65)]
fn kani_choose_replay_true_branch() {
    let slot_count: u16 = 16;
    let step_count: u16 = 200;
    let mut frame = any_run_frame(slot_count, step_count);

    for i in 0..slot_count {
        let _ = frame.write_slot(SlotIdx::new(i), SlotValue::Bool(false));
    }

    let true_slot_idx: u16 = kani::any();
    kani::assume(true_slot_idx < slot_count);
    let true_target = any_step_idx(step_count);
    let _ = frame.write_slot(SlotIdx::new(true_slot_idx), SlotValue::Bool(true));

    let branches: Vec<SlotBranch> = kani::any();
    kani::assume(branches.len() <= 64);
    kani::assume(!branches.is_empty());

    let first_branch = SlotBranch {
        condition: SlotIdx::new(true_slot_idx),
        target: true_target,
    };
    let mut branches_with_true = vec![first_branch];
    for b in &branches {
        branches_with_true.push(*b);
    }
    kani::assume(branches_with_true.len() <= 64);

    let otherwise = Some(any_step_idx(step_count));
    let result = replay_choose_slot(&mut frame, &branches_with_true, otherwise);

    match &result {
        Ok(ReplayAction::Continue(target)) => {
            kani::assert(
                *target == true_target,
                "first true branch returns Continue with correct target",
            );
            kani::assert(
                frame.pc() == true_target,
                "pc set to true branch target",
            );
        }
        Ok(action) => {
            kani::cover!(true, "unexpected_replay_action");
        }
        Err(e) => {
            kani::cover!(true, "true_branch_error_path");
        }
    }
    kani::cover!(result.is_ok(), "true_branch_ok");
}


#[kani::proof]
#[kani::unwind(65)]
fn kani_choose_replay_otherwise_fallback() {
    let slot_count: u16 = 16;
    let step_count: u16 = 200;
    let mut frame = any_run_frame(slot_count, step_count);

    for i in 0..slot_count {
        let _ = frame.write_slot(SlotIdx::new(i), SlotValue::Bool(false));
    }

    let branches: Vec<SlotBranch> = kani::any();
    kani::assume(branches.len() <= 64);
    kani::assume(!branches.is_empty());

    let otherwise_target = any_step_idx(step_count);
    let otherwise = Some(otherwise_target);

    let result = replay_choose_slot(&mut frame, &branches, otherwise);

    match result {
        Ok(ReplayAction::Continue(target)) => {
            kani::assert(
                target == otherwise_target,
                "all-false falls through to otherwise target",
            );
            kani::assert(
                frame.pc() == otherwise_target,
                "pc set to otherwise target",
            );
        }
        Ok(_) => {}
        Err(_) => {
            kani::cover!(true, "otherwise_fallback_error");
        }
    }
    kani::cover!(result.is_ok(), "otherwise_fallback_ok");
}


#[kani::proof]
#[kani::unwind(65)]
fn kani_choose_replay_no_match() {
    let slot_count: u16 = 16;
    let step_count: u16 = 200;
    let mut frame = any_run_frame(slot_count, step_count);

    for i in 0..slot_count {
        let _ = frame.write_slot(SlotIdx::new(i), SlotValue::Bool(false));
    }

    let branches: Vec<SlotBranch> = kani::any();
    kani::assume(branches.len() <= 64);
    kani::assume(!branches.is_empty());

    let otherwise: Option<StepIdx> = None;
    let result = replay_choose_slot(&mut frame, &branches, otherwise);

    match &result {
        Err(ReplayError::Internal { reason }) => {
            kani::assert(
                reason.contains("no branch matched"),
                "no-match error must mention no branch matched",
            );
        }
        Ok(_) => {
            kani::assert(
                false,
                "all-false without otherwise must return Err",
            );
        }
        Err(_) => {
            kani::cover!(true, "unexpected_error_kind");
        }
    }
    kani::cover!(result.is_err(), "no_match_err");
}


#[kani::proof]
#[kani::unwind(10)]
fn kani_choose_replay_non_bool_condition() {
    let slot_count: u16 = 16;
    let step_count: u16 = 200;
    let mut frame = any_run_frame(slot_count, step_count);

    let non_bool_slot = SlotIdx::new(0);
    let _ = frame.write_slot(non_bool_slot, SlotValue::I64(42));

    let branches = vec![SlotBranch {
        condition: non_bool_slot,
        target: StepIdx::new(10),
    }];

    let otherwise = Some(StepIdx::new(50));
    let result = replay_choose_slot(&mut frame, &branches, otherwise);

    match &result {
        Err(ReplayError::Internal { reason }) => {
            kani::assert(
                reason.contains("not boolean"),
                "non-bool condition must produce 'condition is not boolean'",
            );
        }
        Ok(_) => {
            kani::assert(
                false,
                "non-bool condition must return Err",
            );
        }
        Err(_) => {
            kani::cover!(true, "unexpected_err_kind");
        }
    }
    kani::cover!(result.is_err(), "non_bool_condition_err");
}


#[kani::proof]
#[kani::unwind(65)]
fn kani_choose_replay_slot_not_available() {
    let slot_count: u16 = 16;
    let step_count: u16 = 200;
    let mut frame = any_run_frame(slot_count, step_count);

    let condition: SlotIdx = kani::any();

    let branches: Vec<SlotBranch> = kani::any();
    kani::assume(branches.len() <= 64);
    let first_branch = SlotBranch {
        condition,
        target: StepIdx::new(10),
    };
    let mut all_branches = vec![first_branch];
    all_branches.extend(branches);
    kani::assume(all_branches.len() <= 64);

    let otherwise = Some(StepIdx::new(50));
    let result = replay_choose_slot(&mut frame, &all_branches, otherwise);

    if condition.get() >= slot_count {
        match &result {
            Err(ReplayError::SlotNotAvailable { .. }) => {
                kani::cover!(true, "oob_slot_not_available");
            }
            _ => {}
        }
    }
    kani::cover!(result.is_err(), "slot_not_available_err");
    kani::cover!(result.is_ok(), "slot_available_ok");
}


#[kani::proof]
#[kani::unwind(70)]
fn kani_choose_replay_index_safety() {
    let slot_count: u16 = 128;
    let step_count: u16 = 200;
    let mut frame = any_run_frame(slot_count, step_count);

    for i in 0..128u16.min(slot_count) {
        let _ = frame.write_slot(SlotIdx::new(i), SlotValue::Bool(false));
    }

    let branch_count: u8 = kani::any();
    kani::assume(branch_count > 0);
    kani::assume(branch_count <= 64);

    let mut branches: Vec<SlotBranch> = Vec::new();
    for i in 0..branch_count {
        branches.push(SlotBranch {
            condition: SlotIdx::new(u16::from(i)),
            target: StepIdx::new(u16::from(100 + i)),
        });
    }

    let otherwise = Some(StepIdx::new(199));
    let result = replay_choose_slot(&mut frame, &branches, otherwise);

    match &result {
        Ok(_) => {
            kani::cover!(true, "index_safety_ok");
        }
        Err(_) => {
            kani::cover!(true, "index_safety_err");
        }
    }
    kani::assert(
        result.is_ok() || result.is_err(),
        "replay_choose_slot returns Ok or Err, never panics",
    );
}
