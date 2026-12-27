#![forbid(unsafe_code)]

use super::{CoreError, CoreResult, RunFrame, StepIdx, StepState};
use crate::engine::{LaneRearm, lane_rearm};
use crate::workflow::{CompiledNodeKind, CompiledWorkflow};

impl RunFrame {
    /// Re-arms a concurrent for_each lane once `lane_end` has sent the run back to the lane
    /// body for the next item. The live driver and the journal replay both call this.
    ///
    /// # Errors
    /// Refuses, and changes nothing, if a step of the lane failed and no handler inside the
    /// lane recovered it.
    pub fn rearm_concurrent_lane(
        &mut self,
        plan: &CompiledWorkflow,
        lane_end: StepIdx,
    ) -> CoreResult<()> {
        let Some(body) = lane_body(plan, lane_end)? else {
            return Ok(());
        };
        if self.pc() != body || body > lane_end {
            return Ok(());
        }
        // A handler can sit before the step that failed, so every decision reads the states
        // as they were on entry.
        let mut rearmed = Vec::new();
        for raw in body.get()..=lane_end.get() {
            let step = StepIdx::new(raw);
            if self.lane_decision(plan, step, body, lane_end)? == LaneRearm::Pending {
                rearmed.push(step);
            }
        }
        rearmed.into_iter().try_for_each(|step| self.rearm(step))
    }

    fn lane_decision(
        &self,
        plan: &CompiledWorkflow,
        step: StepIdx,
        body: StepIdx,
        lane_end: StepIdx,
    ) -> CoreResult<LaneRearm> {
        let state = self.step_state(step)?;
        // The body is re-armed when the next item enters it.
        if step == body && state == StepState::Succeeded {
            return Ok(LaneRearm::Keep);
        }
        let handled = state == StepState::Failed
            && self.recovered_by_handler(plan, step, |_, handler| {
                body <= handler && handler <= lane_end
            })?;
        match lane_rearm(state, handled) {
            LaneRearm::Refuse => Err(CoreError::InternalInvariantViolation {
                reason: "unhandled failure inside a concurrent lane".into(),
            }),
            decision => Ok(decision),
        }
    }
}

fn lane_body(plan: &CompiledWorkflow, lane_end: StepIdx) -> CoreResult<Option<StepIdx>> {
    let node = |step| {
        plan.node(step)
            .ok_or(CoreError::InvalidProgramCounter { step })
    };
    let CompiledNodeKind::ConcurrentLaneEnd { owner, .. } = node(lane_end)?.kind else {
        return Ok(None);
    };
    Ok(match node(owner)?.kind {
        CompiledNodeKind::ForEachConcurrentStart { body, .. } => Some(body),
        _ => None,
    })
}
