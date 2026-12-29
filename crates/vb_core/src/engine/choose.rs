#![forbid(unsafe_code)]

use crate::errors::EngineError;
use crate::ids::StepIdx;
use crate::value::SlotValue;
use crate::value_store::ValueStore;
use crate::workflow::{CompiledWorkflow, ExprBranch, SlotBranch};

pub(super) fn choose_expr_branch(
    plan: &CompiledWorkflow,
    run: &mut crate::frame::RunFrame,
    store: &mut ValueStore,
    branches: &[ExprBranch],
    otherwise: Option<StepIdx>,
) -> Result<crate::EngineSignal, EngineError> {
    let next = choose_expr_target(plan, run, store, branches, otherwise)?;
    jump_to(run, next)
}

fn choose_expr_target(
    plan: &CompiledWorkflow,
    run: &crate::RunFrame,
    store: &mut ValueStore,
    branches: &[ExprBranch],
    otherwise: Option<StepIdx>,
) -> Result<StepIdx, EngineError> {
    let mut index = 0usize;
    while super::operand_policy::remaining(index, branches.len()) {
        let branch = branches
            .get(index)
            .ok_or(EngineError::InternalInvariantViolation {
                reason: "choose expr branch index checked by loop bound".into(),
            })?;
        if let Some(target) = choose_expr_branch_target(plan, run, store, *branch)? {
            return Ok(target);
        }
        index = index.checked_add(1).ok_or({
            EngineError::InternalInvariantViolation {
                reason: "choose expr branch index overflow".into(),
            }
        })?;
    }

    otherwise.ok_or(EngineError::MissingNextStep { step: run.pc() })
}

fn choose_expr_branch_target(
    plan: &CompiledWorkflow,
    run: &crate::RunFrame,
    store: &mut ValueStore,
    branch: ExprBranch,
) -> Result<Option<StepIdx>, EngineError> {
    let (value, _taint) =
        super::expr_eval::eval_expr_with_store(plan, run, store, branch.condition)?;
    match value {
        SlotValue::Bool(take) => {
            Ok(super::operand_policy::selected(take, branch.target.get()).map(StepIdx::new))
        }
        other => Err(EngineError::TypeMismatch {
            expected: "boolean",
            found: other.type_name(),
        }),
    }
}

pub(super) fn choose_slot_branch(
    run: &mut crate::frame::RunFrame,
    branches: &[SlotBranch],
    otherwise: Option<StepIdx>,
) -> Result<crate::EngineSignal, EngineError> {
    let next = choose_slot_target(run, branches, otherwise)?;
    jump_to(run, next)
}

fn choose_slot_target(
    run: &crate::RunFrame,
    branches: &[SlotBranch],
    otherwise: Option<StepIdx>,
) -> Result<StepIdx, EngineError> {
    let mut index = 0usize;
    while super::operand_policy::remaining(index, branches.len()) {
        let branch = branches
            .get(index)
            .ok_or(EngineError::InternalInvariantViolation {
                reason: "choose slot branch index checked by loop bound".into(),
            })?;
        if let Some(target) = choose_slot_branch_target(run, *branch)? {
            return Ok(target);
        }
        index = index.checked_add(1).ok_or({
            EngineError::InternalInvariantViolation {
                reason: "choose slot branch index overflow".into(),
            }
        })?;
    }

    otherwise.ok_or(EngineError::MissingNextStep { step: run.pc() })
}

fn choose_slot_branch_target(
    run: &crate::RunFrame,
    branch: SlotBranch,
) -> Result<Option<StepIdx>, EngineError> {
    match run.read_slot(branch.condition)? {
        SlotValue::Bool(take) => {
            Ok(super::operand_policy::selected(*take, branch.target.get()).map(StepIdx::new))
        }
        value => Err(EngineError::TypeMismatch {
            expected: "boolean",
            found: value.type_name(),
        }),
    }
}

fn jump_to(
    run: &mut crate::frame::RunFrame,
    target: StepIdx,
) -> Result<crate::EngineSignal, EngineError> {
    run.set_pc(target)?;
    run.increment_executed()?;
    Ok(crate::EngineSignal::Continue)
}

#[cfg(test)]
mod tests;

#[cfg(kani)]
#[kani::proof]
fn slot_scan_decisions() {
    use super::operand_policy::{remaining, selected};
    let index: usize = kani::any();
    let count: usize = kani::any();
    let target: u16 = kani::any();
    let condition = SlotValue::Bool(kani::any());
    let scanning = remaining(index, count);
    let next = scanning.then(|| index.checked_add(1)).flatten();
    kani::assert(
        next.is_some() == (index < count) && scanning == next.is_some(),
        "scan advances exactly for an in-bounds branch without overflow",
    );
    let choice = selected(condition.is_true(), target);
    kani::assert(
        choice
            == match condition {
                SlotValue::Bool(true) => Some(target),
                _ => None,
            },
        "only a true slot selects the unchanged target",
    );
    kani::cover!(index == count && !scanning, "scan stops at end");
    kani::cover!(scanning && choice == Some(u16::MAX), "last target selected");
    kani::cover!(scanning && choice.is_none(), "false branch skipped");
}
