use super::driver::Driver;
use super::{TraceReplayMode, invalid};
use crate::recovery::RecoveryResult;
use vb_core::replay::{ReplayAction, SuspensionKind};
use vb_core::{CompiledNodeKind as K, Deadline, SlotIdx, StepIdx, StepState};

#[path = "steps/owned_required.rs"]
mod owned_required;

impl Driver<'_> {
    pub(super) fn start(&mut self, step: StepIdx) -> RecoveryResult<()> {
        if self.active.is_some() || self.frame.pc() != step || self.finished {
            return Err(invalid(
                step,
                "StepStarted differs from replay control edge",
            ));
        }
        vb_core::replay::step::prepare_concurrent_trace_start(self.plan, &mut self.frame, step)
            .map_err(|error| invalid(step, format!("{error:?}")))?;
        self.frame
            .mark_running(step)
            .map_err(|e| invalid(step, e.to_string()))?;
        let node = self
            .plan
            .node(step)
            .ok_or_else(|| invalid(step, "step node missing"))?;
        let concurrent = vb_core::replay::step::replay_concurrent_trace_step(
            self.plan,
            &mut self.frame,
            &mut self.store,
            node,
        )
        .map_err(|error| invalid(step, format!("{error:?}")))?;
        let action =
            match concurrent.or(suspension_failure_action(self.plan, &mut self.frame, node)?) {
                Some(action) => action,
                None => vb_core::replay::step::replay_step_with_collect(
                    node,
                    &mut self.frame,
                    &mut self.store,
                    self.plan,
                    &mut self.collect,
                )
                .map_err(|e| invalid(step, format!("artifact replay failed: {e:?}")))?,
            };
        mark_untimed_wait(step, &node.kind, &action, &mut self.frame)?;
        let prefix = self
            .plan
            .source_metadata()
            .map_or(0, |metadata| metadata.symbols_count());
        if self.mode == TraceReplayMode::Scalar
            && self.store.total_arena_count() != u64::from(prefix)
        {
            return Err(invalid(
                step,
                "runtime arena allocation outside scalar replay scope",
            ));
        }
        if matches!(
            action,
            ReplayAction::Suspended {
                kind: SuspensionKind::AskPending
                    | SuspensionKind::WaitUntil
                    | SuspensionKind::WaitEvent,
                ..
            }
        ) {
            self.frame
                .increment_executed()
                .map_err(|e| invalid(step, e.to_string()))?;
        }
        self.active = Some((step, action));
        self.captures.clear();
        self.answered = false;
        Ok(())
    }

    pub(super) fn required(
        &self,
        step: StepIdx,
        action: &ReplayAction,
    ) -> RecoveryResult<Vec<SlotIdx>> {
        let node = self
            .plan
            .node(step)
            .ok_or_else(|| invalid(step, "writer node missing"))?;
        let mut slots: Vec<_> = node.output.slot().into_iter().collect();
        owned_required::add_owned_required(&node.kind, node.output.slot(), action, &mut slots);
        Ok(slots)
    }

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
        vb_core::replay::step::finish_concurrent_trace_step(self.plan, &mut self.frame, step)
            .map_err(|error| invalid(step, format!("{error:?}")))?;
        if let Some(region) = self.plan.loop_region(step)
            && self.frame.pc() == region.body()
        {
            self.rearm(step, region.body())?;
        }
        Ok(())
    }

    pub(super) fn failed(&mut self, step: StepIdx) -> RecoveryResult<()> {
        if self.active.as_ref().map(|value| value.0) != Some(step)
            || self.frame.step_state(step).ok() != Some(StepState::Failed)
        {
            return Err(invalid(step, "failure does not match artifact replay"));
        }
        self.active = None;
        Ok(())
    }

    fn rearm(&mut self, control: StepIdx, body: StepIdx) -> RecoveryResult<()> {
        let region = self
            .plan
            .loop_region(control)
            .ok_or_else(|| invalid(control, "owned loop cache missing"))?;
        if region.body() != body
            || self.frame.step_state(region.start()).ok() != Some(StepState::Succeeded)
        {
            return Err(invalid(control, "owned start authority missing"));
        }
        for raw in body.get()..=control.get() {
            let step = StepIdx::new(raw);
            match self
                .frame
                .step_state(step)
                .map_err(|e| invalid(step, e.to_string()))?
            {
                StepState::Pending | StepState::Succeeded => {}
                StepState::Failed => self
                    .frame
                    .validate_handled_failure_rearm(self.plan, control, step)
                    .map_err(|e| invalid(step, e.to_string()))?,
                _ => return Err(invalid(step, "active state at replay backedge")),
            }
        }
        for raw in body.get()..control.get() {
            let step = StepIdx::new(raw);
            if self.frame.step_state(step).ok() == Some(StepState::Failed) {
                self.frame
                    .rearm_handled_failure(self.plan, control, step)
                    .map_err(|e| invalid(step, e.to_string()))?;
            }
        }
        for raw in body.get()..=control.get() {
            let step = StepIdx::new(raw);
            if self.frame.step_state(step).ok() == Some(StepState::Succeeded) {
                self.frame
                    .mark_pending(step)
                    .map_err(|e| invalid(step, e.to_string()))?;
            }
        }
        Ok(())
    }
}

fn mark_untimed_wait(
    step: StepIdx,
    kind: &K,
    action: &ReplayAction,
    frame: &mut vb_core::RunFrame,
) -> RecoveryResult<()> {
    if matches!(
        kind,
        K::WaitEvent {
            timeout_slot: Deadline::Unset,
            ..
        }
    ) && matches!(
        action,
        ReplayAction::Suspended {
            kind: SuspensionKind::WaitEvent,
            ..
        }
    ) {
        frame
            .mark_waiting(step)
            .map_err(|error| invalid(step, format!("{error:?}")))?;
    }
    Ok(())
}

fn suspension_failure_action(
    plan: &vb_core::CompiledWorkflow,
    frame: &mut vb_core::RunFrame,
    node: &vb_core::CompiledNode,
) -> RecoveryResult<Option<ReplayAction>> {
    let Err(error) = validate_suspension_inputs(frame, &node.kind) else {
        return Ok(None);
    };
    frame
        .mark_failed(node.id)
        .map_err(|e| invalid(node.id, e.to_string()))?;
    match vb_core::engine::route_error_handler(plan, frame, node.id, &error)
        .map_err(|e| invalid(node.id, e.to_string()))?
    {
        vb_core::engine::ErrorHandlerOutcome::Routed => {
            Ok(Some(ReplayAction::Continue(frame.pc())))
        }
        _ => Err(invalid(node.id, error.to_string())),
    }
}

fn validate_suspension_inputs(frame: &vb_core::RunFrame, kind: &K) -> vb_core::CoreResult<()> {
    use vb_core::engine::suspension::{validate_ask_inputs, validate_numeric};
    match *kind {
        K::Ask {
            prompt,
            timeout_slot,
        } => validate_ask_inputs(frame, prompt, timeout_slot.slot()),
        K::WaitUntil { deadline_slot } => {
            validate_numeric(*frame.read_slot(deadline_slot)?, "deadline")
        }
        K::WaitEvent {
            event,
            timeout_slot,
        } => {
            validate_numeric(*frame.read_slot(event)?, "event")?;
            if let Some(slot) = timeout_slot.slot() {
                validate_numeric(*frame.read_slot(slot)?, "timeout")?;
            }
            Ok(())
        }
        _ => Ok(()),
    }
}
