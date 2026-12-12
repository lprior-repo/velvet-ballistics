#![forbid(unsafe_code)]

use vb_core::engine::StepBudget;

use crate::engine::types::{RuntimeEngineError, RuntimeEngineResult};

pub(super) fn try_consume_step_budget(budget: &mut StepBudget) -> RuntimeEngineResult<bool> {
    budget.try_take().map_err(RuntimeEngineError::Core)
}
