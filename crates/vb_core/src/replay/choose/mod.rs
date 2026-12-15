#![forbid(unsafe_code)]

use crate::frame::RunFrame;
use crate::ids::StepIdx;
use crate::value::SlotValue;

use super::{ReplayAction, ReplayError, engine_to_replay_err, eval_expr_for_replay};

pub fn replay_choose_slot(
    run: &mut RunFrame,
    branches: &[crate::workflow::SlotBranch],
    otherwise: Option<StepIdx>,
) -> Result<ReplayAction, ReplayError> {
    let mut index = 0usize;
    while index < branches.len() {
        let branch = branches.get(index).ok_or(ReplayError::Internal {
            reason: "choose_slot branch index checked by loop bound",
        })?;
        let value =
            run.slot_cell(branch.condition)
                .flatten()
                .ok_or(ReplayError::SlotNotAvailable {
                    slot: branch.condition,
                })?;
        match value {
            SlotValue::Bool(true) => {
                run.set_pc_checked(branch.target)
                    .ok_or(ReplayError::StepNotFound {
                        step: branch.target,
                    })?;
                run.increment_executed_checked()
                    .ok_or(ReplayError::Internal {
                        reason: "executed counter overflow",
                    })?;
                return Ok(ReplayAction::Continue(branch.target));
            }
            SlotValue::Bool(false) => {}
            _ => {
                return Err(ReplayError::Internal {
                    reason: "choose_slot condition is not boolean",
                });
            }
        }
        index = index.checked_add(1).ok_or(ReplayError::Internal {
            reason: "choose_slot branch index overflow",
        })?;
    }
    let target = otherwise.ok_or(ReplayError::Internal {
        reason: "choose_slot no branch matched and no otherwise",
    })?;
    run.set_pc_checked(target)
        .ok_or(ReplayError::StepNotFound { step: target })?;
    run.increment_executed_checked()
        .ok_or(ReplayError::Internal {
            reason: "executed counter overflow",
        })?;
    Ok(ReplayAction::Continue(target))
}

pub fn replay_choose_expr(
    plan: &crate::workflow::CompiledWorkflow,
    run: &mut RunFrame,
    store: &mut crate::value_store::ValueStore,
    branches: &[crate::workflow::ExprBranch],
    otherwise: Option<StepIdx>,
) -> Result<ReplayAction, ReplayError> {
    let mut index = 0usize;
    while index < branches.len() {
        let branch = branches.get(index).ok_or(ReplayError::Internal {
            reason: "choose_expr branch index checked by loop bound",
        })?;
        let (value, _taint) = eval_expr_for_replay(plan, run, store, branch.condition)?;
        match value {
            SlotValue::Bool(true) => {
                run.set_pc(branch.target).map_err(engine_to_replay_err)?;
                run.increment_executed()
                    .map_err(|_| ReplayError::Internal {
                        reason: "executed counter overflow",
                    })?;
                return Ok(ReplayAction::Continue(branch.target));
            }
            SlotValue::Bool(false) => {}
            _ => {
                return Err(ReplayError::Internal {
                    reason: "choose_expr condition is not boolean",
                });
            }
        }
        index = index.checked_add(1).ok_or(ReplayError::Internal {
            reason: "choose_expr branch index overflow",
        })?;
    }
    let target = otherwise.ok_or(ReplayError::Internal {
        reason: "choose_expr no branch matched and no otherwise",
    })?;
    run.set_pc(target).map_err(engine_to_replay_err)?;
    run.increment_executed()
        .map_err(|_| ReplayError::Internal {
            reason: "executed counter overflow",
        })?;
    Ok(ReplayAction::Continue(target))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::frame::RunFrame;
    use crate::ids::{RunId, SlotIdx, StepIdx};
    use crate::value::SlotValue;
    use crate::workflow::SlotBranch;

    fn make_frame(slot_count: u16) -> Result<RunFrame, crate::CoreError> {
        RunFrame::new(RunId::new(1), StepIdx::new(0), 5, slot_count)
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
}

#[cfg(kani)]
#[path = "../../verification/kani/replay_choose_kani/mod.rs"]
mod kani;
