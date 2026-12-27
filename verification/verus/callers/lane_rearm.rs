const CALLS: [&str; 3] = ["engine::lane_rearm", ".lane_decision", ".rearm_concurrent_lane"];

#[path = "crates/vb_core/src/frame/lane_handled_rearm.rs"]
mod lane_handled_rearm {
impl RunFrame {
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
}

#[path = "crates/vb_core/src/frame/handled_failure_rearm.rs"]
mod handled_failure_rearm {
impl RunFrame {
    pub(super) fn rearm(&mut self, step: StepIdx) -> CoreResult<()> {
        let state = self
            .states
            .get_mut(step.as_usize())
            .ok_or(CoreError::StepStateOutOfBounds { step })?;
        *state = StepState::Pending;
        Ok(())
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
}

#[path = "crates/vb_runtime/src/engine/drive/transitions.rs"]
mod transitions {
fn rearm_after_success(
    plan: &CompiledWorkflow,
    run: &mut RunFrame,
    step: &DriveStep<'_>,
) -> RuntimeEngineResult<()> {
    owned_continuation_rearm(plan, run, step)?;
    run.rearm_concurrent_lane(plan, step.pc)
        .map_err(RuntimeEngineError::Core)
}

}

#[path = "crates/vb_storage/src/recovery/complete_scalar/steps.rs"]
mod steps {
impl Driver<'_> {
    pub(super) fn succeeded(&mut self, step: StepIdx, output: SlotIdx) -> RecoveryResult<()> {
        let (active, action) = self
            .active
            .as_ref()
            .ok_or_else(|| invalid(step, "success without start"))?;
        if *active != step || self.frame.step_state(step).ok() == Some(StepState::Failed) {
            return Err(invalid(step, "success does not match execution"));
        }
        let expected = match self.ask {
            Some((_, _, answer)) => answer,
            None => self
                .plan
                .node(step)
                .ok_or_else(|| invalid(step, "writer node missing"))?
                .output
                .slot()
                .unwrap_or(SlotIdx::new(0)),
        };
        if output != expected {
            return Err(invalid(
                step,
                "success output receipt differs from compiled writer",
            ));
        }
        if let Some((ask, _, slot)) = self.ask {
            if ask != step || !self.answered || !self.captures.contains(&slot) {
                return Err(invalid(step, "incomplete Ask completion receipt"));
            }
            self.ask = None;
        } else {
            if !matches!(action, ReplayAction::Continue(_) | ReplayAction::Finished)
                || self
                    .required(*active, action)?
                    .iter()
                    .any(|slot| !self.captures.contains(slot))
            {
                return Err(invalid(step, "incomplete successful step receipt"));
            }
            self.frame
                .mark_succeeded(step)
                .map_err(|e| invalid(step, e.to_string()))?;
        }
        self.finished = matches!(action, ReplayAction::Finished);
        self.active = None;
        self.frame
            .rearm_concurrent_lane(self.plan, step)
            .map_err(|error| invalid(step, error.to_string()))?;
        if let Some(region) = self.plan.loop_region(step)
            && self.frame.pc() == region.body()
        {
            self.rearm(step, region.body())?;
        }
        Ok(())
    }

}
}
