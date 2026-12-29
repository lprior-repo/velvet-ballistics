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
    let (cursor, cells) = crate::frame::replay_view(run);
    choose_slot(cursor, cells, branches, otherwise)
        .map(ReplayAction::Continue)
        .map_err(ReplayError::from)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ChoiceError {
    Missing(crate::ids::SlotIdx),
    Step(StepIdx),
    Internal { reason: &'static str },
}

impl From<ChoiceError> for ReplayError {
    fn from(error: ChoiceError) -> Self {
        match error {
            ChoiceError::Missing(slot) => Self::SlotNotAvailable { slot },
            ChoiceError::Step(step) => Self::StepNotFound { step },
            ChoiceError::Internal { reason } => Self::Internal { reason },
        }
    }
}

pub(crate) fn choose_slot(
    cursor: crate::frame::ReplayCursor<'_>,
    cells: &[crate::value::SlotCell],
    branches: &[crate::workflow::SlotBranch],
    otherwise: Option<StepIdx>,
) -> Result<StepIdx, ChoiceError> {
    let mut selected = otherwise;
    let mut index = 0usize;
    while let Some(branch) = branches.get(index) {
        let value = cells
            .get(branch.condition.as_usize())
            .and_then(crate::value::SlotCell::value_ref)
            .ok_or(ChoiceError::Missing(branch.condition))?;
        match value {
            SlotValue::Bool(true) => {
                selected = Some(branch.target);
                break;
            }
            SlotValue::Bool(false) => {
                index = index.checked_add(1).ok_or(ChoiceError::Internal {
                    reason: "choose_slot branch index overflow",
                })?;
            }
            _ => {
                return Err(ChoiceError::Internal {
                    reason: "choose_slot condition is not boolean",
                });
            }
        }
    }
    let target = selected.ok_or(ChoiceError::Internal {
        reason: "choose_slot no branch matched and no otherwise",
    })?;
    crate::frame::assign_pc(cursor.pc, cursor.step_count, target)
        .ok_or(ChoiceError::Step(target))?;
    *cursor.executed = cursor
        .executed
        .checked_add(1)
        .ok_or(ChoiceError::Internal {
            reason: "executed counter overflow",
        })?;
    Ok(target)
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
mod tests;

#[cfg(kani)]
#[path = "../../verification/kani/replay_choose_kani/mod.rs"]
mod kani;
