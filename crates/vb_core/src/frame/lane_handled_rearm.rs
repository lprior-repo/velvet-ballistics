#![forbid(unsafe_code)]

use super::{CoreError, CoreResult, RunFrame, StepIdx, StepState};
use crate::workflow::CompiledWorkflow;

fn unauthorized() -> CoreError {
    CoreError::InvalidCompiledWorkflow {
        reason: "handled lane failure lacks an in-lane recovery",
    }
}

impl RunFrame {
    /// Re-arms a failure inside the concurrent lane `[body, lane_end]` whose handler
    /// has already run inside that same lane. Any other failure is refused.
    pub fn rearm_handled_lane_failure(
        &mut self,
        plan: &CompiledWorkflow,
        body: StepIdx,
        lane_end: StepIdx,
        failed: StepIdx,
    ) -> CoreResult<()> {
        if body > failed || failed > lane_end || self.step_state(failed)? != StepState::Failed {
            return Err(unauthorized());
        }
        let handler = plan
            .node(failed)
            .and_then(|node| node.routing.error.handler())
            .ok_or_else(unauthorized)?;
        if handler < body || handler > lane_end || self.step_state(handler)? != StepState::Succeeded
        {
            return Err(unauthorized());
        }
        let state = self
            .states
            .get_mut(failed.as_usize())
            .ok_or(CoreError::StepStateOutOfBounds { step: failed })?;
        *state = StepState::Pending;
        Ok(())
    }
}
