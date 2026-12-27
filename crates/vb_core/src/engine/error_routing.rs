#![forbid(unsafe_code)]

use crate::HasSymbolicCode;
use crate::errors::EngineError;
use crate::frame::RunFrame;
use crate::ids::{SlotIdx, StepIdx};
use crate::value::SlotValue;
use crate::workflow::CompiledWorkflow;

#[cfg(test)]
use crate::workflow::CompiledNode;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum ErrorHandlerOutcome {
    Routed,
    NoHandler,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ErrorSlotData {
    pub code: Box<str>,
    pub message: Box<str>,
    pub failed_step: StepIdx,
}

impl ErrorSlotData {
    #[must_use]
    #[cold]
    pub fn from_engine_error(error: &EngineError, failed_step: StepIdx) -> Self {
        let code = error_code_string(error);
        let message = format!("{error}");
        Self {
            code,
            message: message.into_boxed_str(),
            failed_step,
        }
    }
}

fn engine_error_static_code(error: &EngineError) -> &'static str {
    match error {
        EngineError::LifecycleStorageUnavailable { .. } => "LIFECYCLE_STORAGE_UNAVAILABLE",
        EngineError::LifecycleDuplicateRequest { .. } => "LIFECYCLE_DUPLICATE_REQUEST",
        EngineError::LifecycleInvalidTransition { .. } => "LIFECYCLE_INVALID_TRANSITION",
        _ => error.symbolic_code().as_str(),
    }
}

fn error_code_string(error: &EngineError) -> Box<str> {
    error
        .runtime_code()
        .map(|code| code.into())
        .unwrap_or_else(|| engine_error_static_code(error).into())
}

/// Whether the engine sends a failure of this kind of step to the handler of its node. A
/// failed action is reported by its worker, and a failure of the other two ends the run.
#[must_use]
pub const fn routes_step_failure(kind: &crate::workflow::CompiledNodeKind) -> bool {
    use crate::workflow::CompiledNodeKind as K;
    !matches!(
        kind,
        K::Do { .. } | K::RetryCheck { .. } | K::ErrorHandler { .. }
    )
}

pub fn route_error_handler(
    plan: &CompiledWorkflow,
    run: &mut RunFrame,
    failed_step: StepIdx,
    error: &EngineError,
) -> Result<ErrorHandlerOutcome, EngineError> {
    let node = plan
        .node(failed_step)
        .ok_or(EngineError::InvalidProgramCounter { step: failed_step })?;
    let crate::workflow::ErrorRouting::Handler {
        handler: handler_step,
        ..
    } = node.routing.error
    else {
        return Ok(ErrorHandlerOutcome::NoHandler);
    };

    let error_slot = plan.resolved_error_slot(node);

    if let Some(error_slot) = error_slot {
        write_error_slot(run, error_slot, error, failed_step)?;
    }

    abandon_together_scopes(plan, run, failed_step, handler_step)?;
    advance_to_handler(run, handler_step)?;
    Ok(ErrorHandlerOutcome::Routed)
}

pub fn abandon_together_scopes(
    plan: &CompiledWorkflow,
    run: &mut RunFrame,
    failed: StepIdx,
    handler: StepIdx,
) -> Result<(), EngineError> {
    let count = abandoned_together_count(plan, run, failed, handler)?;
    run.sub_parallel_in_flight(count)
}

pub fn abandoned_together_count(
    plan: &CompiledWorkflow,
    run: &RunFrame,
    failed: StepIdx,
    handler: StepIdx,
) -> Result<u16, EngineError> {
    let mut count = 0u16;
    for raw in 0..plan.node_count() {
        let step = StepIdx::new(raw);
        let node = plan
            .node(step)
            .ok_or(EngineError::InvalidProgramCounter { step })?;
        if let Some(branch_count) = abandoned_group_branch_count(node, run, failed, handler)? {
            count =
                count
                    .checked_add(branch_count)
                    .ok_or(EngineError::InternalInvariantViolation {
                        reason: "parallel_in_flight overflow".into(),
                    })?;
        }
    }
    if count > run.parallel_in_flight() {
        return Err(EngineError::InternalInvariantViolation {
            reason: "parallel_in_flight underflow".into(),
        });
    }
    Ok(count)
}

fn abandoned_group_branch_count(
    node: &crate::workflow::CompiledNode,
    run: &RunFrame,
    failed: StepIdx,
    handler: StepIdx,
) -> Result<Option<u16>, EngineError> {
    if let crate::workflow::CompiledNodeKind::TogetherStart { ref branches, join } = node.kind
        && node.id < failed
        && failed <= join
        && !(node.id < handler && handler <= join)
        && run.step_state(node.id)? == crate::frame::StepState::Succeeded
        && run.step_state(join)? != crate::frame::StepState::Succeeded
    {
        let branches = u16::try_from(branches.len())
            .map_err(|_| EngineError::TogetherBranchLimitExceeded { max: u16::MAX })?;
        return Ok(Some(branches));
    }
    Ok(None)
}

#[inline]
fn advance_to_handler(run: &mut RunFrame, handler_step: StepIdx) -> Result<(), EngineError> {
    run.set_pc(handler_step)?;
    run.increment_executed()?;
    Ok(())
}

fn write_error_slot(
    run: &mut RunFrame,
    error_slot: SlotIdx,
    _error: &EngineError,
    failed_step: StepIdx,
) -> Result<(), EngineError> {
    run.write_slot(error_slot, SlotValue::I64(i64::from(failed_step.get())))?;
    Ok(())
}

#[cfg(test)]
#[must_use]
fn has_error_handler(node: &CompiledNode) -> bool {
    node.routing.error.handler().is_some()
}

#[cfg(test)]
#[path = "error_routing/tests.rs"]
mod tests;
