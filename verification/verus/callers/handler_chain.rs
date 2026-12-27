const CALLS: [&str; 4] = ["engine::chain_step", "rearm_bounds::owns_failure", "rearm_bounds::advances", ".recovered_by_handler"];

#[path = "crates/vb_core/src/frame/handled_failure_rearm.rs"]
mod handled_failure_rearm {
impl RunFrame {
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

}
}

#[path = "crates/vb_core/src/frame/lane_handled_rearm.rs"]
mod lane_handled_rearm {
impl RunFrame {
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
}
