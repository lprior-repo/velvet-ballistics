#![forbid(unsafe_code)]

use super::{CoreError, CoreResult, RunFrame, StepIdx, StepState};
use crate::engine::{ChainStep, chain_step};
use crate::workflow::CompiledWorkflow;

fn unauthorized() -> CoreError {
    CoreError::InvalidCompiledWorkflow {
        reason: "handled failure lacks successful owned recovery",
    }
}

impl RunFrame {
    /// Follows the handlers from `failed` to one that succeeded. `owns(step, handler)` says
    /// whether the handler of `step` lies in the region that is re-armed.
    pub(super) fn recovered_by_handler(
        &self,
        plan: &CompiledWorkflow,
        failed: StepIdx,
        owns: impl Fn(StepIdx, StepIdx) -> bool,
    ) -> CoreResult<bool> {
        let mut current = failed;
        for _ in 0..plan.node_count() {
            let Some(handler) = plan
                .node(current)
                .and_then(|node| node.routing.error.handler())
            else {
                return Ok(false);
            };
            match chain_step(owns(current, handler), self.step_state(handler)?) {
                ChainStep::Recovered => return Ok(true),
                ChainStep::Follow => current = handler,
                ChainStep::Unrecovered => return Ok(false),
            }
        }
        Ok(false)
    }

    /// Puts a step back to Pending. The caller has decided that the step may run again.
    pub(super) fn rearm(&mut self, step: StepIdx) -> CoreResult<()> {
        let state = self
            .states
            .get_mut(step.as_usize())
            .ok_or(CoreError::StepStateOutOfBounds { step })?;
        *state = StepState::Pending;
        Ok(())
    }

    pub fn validate_handled_failure_rearm(
        &self,
        plan: &CompiledWorkflow,
        control: StepIdx,
        failed: StepIdx,
    ) -> CoreResult<()> {
        let Some(region) = plan.loop_region(control) else {
            return Err(unauthorized());
        };
        if self.pc() != region.body()
            || self.step_state(region.start())? != StepState::Succeeded
            || self.step_state(control)? != StepState::Succeeded
            || !super::rearm_bounds::owns_failure(region.body().get(), failed.get(), control.get())
            || self.step_state(failed)? != StepState::Failed
        {
            return Err(unauthorized());
        }
        let recovered = self.recovered_by_handler(plan, failed, |step, handler| {
            super::rearm_bounds::advances(step.get(), handler.get(), control.get())
        })?;
        if recovered {
            Ok(())
        } else {
            Err(unauthorized())
        }
    }

    pub fn rearm_handled_failure(
        &mut self,
        plan: &CompiledWorkflow,
        control: StepIdx,
        failed: StepIdx,
    ) -> CoreResult<()> {
        self.validate_handled_failure_rearm(plan, control, failed)?;
        self.rearm(failed)
    }
}
