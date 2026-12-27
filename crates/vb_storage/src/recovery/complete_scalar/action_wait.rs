#![forbid(unsafe_code)]

use super::driver::Driver;
use super::invalid;
use crate::recovery::RecoveryResult;
use crate::recovery::hydrate_support::verify_action_ticket_event;
use vb_core::action::ActionTicket;
use vb_core::replay::{ReplayAction, SuspensionKind};
use vb_core::{
    CompiledNodeKind as K, CompiledWorkflow, Deadline, RunFrame, SlotIdx, SlotValue, StepIdx,
    StepState, WorkflowDigest,
};

#[derive(Debug)]
pub(super) struct ScheduledAction {
    pub(super) ticket: ActionTicket,
    pub(super) output: SlotIdx,
    pub(super) abi_digest: WorkflowDigest,
    pub(super) input: SlotIdx,
}

#[path = "action_retry.rs"]
mod action_retry;

impl Driver<'_> {
    pub(super) fn pending_boundary(&self) -> bool {
        match self.active.as_ref() {
            Some((step, ReplayAction::Suspended { kind, .. })) => match kind {
                SuspensionKind::ActionPending => self.action.is_some(),
                SuspensionKind::WaitUntil => self.waiting.is_some(),
                SuspensionKind::WaitEvent => {
                    self.waiting.is_some() || self.untimed_wait_is_waiting(*step)
                }
                SuspensionKind::AskPending => {
                    self.ask.is_some() && self.answer.is_none() && !self.answered
                }
                _ => false,
            },
            _ => false,
        }
    }

    fn untimed_wait_is_waiting(&self, step: StepIdx) -> bool {
        matches!(
            self.plan.node(step).map(|node| &node.kind),
            Some(K::WaitEvent {
                timeout_slot: Deadline::Unset,
                ..
            })
        ) && self.frame.step_state(step).ok() == Some(StepState::Waiting)
    }

    pub(super) fn scheduled_action(
        &mut self,
        ticket: ActionTicket,
        input: SlotIdx,
        output: SlotIdx,
        abi_digest: WorkflowDigest,
    ) -> RecoveryResult<()> {
        verify_action_ticket_event(self.frame.run_id(), ticket)?;
        let (active, action) = self
            .active
            .as_ref()
            .ok_or_else(|| invalid(ticket.step, "action schedule without active step"))?;
        if *active != ticket.step
            || !matches!(
                action,
                ReplayAction::Suspended {
                    kind: SuspensionKind::ActionPending,
                    ..
                }
            )
            || self.action.is_some()
        {
            return Err(invalid(ticket.step, "action schedule authority mismatch"));
        }
        let node = self
            .plan
            .node(ticket.step)
            .ok_or_else(|| invalid(ticket.step, "Do node missing"))?;
        let K::Do {
            action: expected,
            input: expected_input,
            ..
        } = &node.kind
        else {
            return Err(invalid(ticket.step, "action schedule on non-Do node"));
        };
        let expected_capacity = node.retry.map_or(1, |policy| policy.max_attempts);
        if ticket.action != *expected
            || input != *expected_input
            || node.output.slot() != Some(output)
            || ticket.attempt == 0
            || ticket.run_attempt != self.run_attempt()
            || ticket.capacity != expected_capacity
            || self.settled_retry_fence.is_some_and(|previous| {
                ticket.seq.get() != self.frame.executed() || ticket.fencing_token <= previous
            })
        {
            return Err(invalid(
                ticket.step,
                "action ticket differs from compiled Do",
            ));
        }
        self.validate_retry_schedule(ticket)?;
        if self.settled_retry_fence.is_some() {
            self.settled_retry_fence = Some(ticket.fencing_token);
        }
        self.action = Some(ScheduledAction {
            ticket,
            output,
            abi_digest,
            input,
        });
        Ok(())
    }

    pub(super) fn action_failed(
        &mut self,
        step: StepIdx,
        action_id: vb_core::ActionId,
        attempt: u16,
        tail: &[crate::JournalEvent],
    ) -> RecoveryResult<()> {
        let (active, action) = self
            .active
            .as_ref()
            .ok_or_else(|| invalid(step, "action failure without active step"))?;
        if *active != step
            || !matches!(
                action,
                ReplayAction::Suspended {
                    kind: SuspensionKind::ActionPending,
                    ..
                }
            )
            || self.action.is_none()
        {
            return Err(invalid(step, "action failure authority mismatch"));
        }
        self.validate_failed_schedule(step, action_id, attempt)?;
        if let Some(ticket) = self.selected_retry(tail)? {
            self.frame
                .mark_waiting(step)
                .and_then(|()| self.frame.set_pc(step))
                .map_err(|error| invalid(step, error.to_string()))?;
            self.retry_ticket = Some(ticket);
            self.action = None;
            self.active = None;
            return Ok(());
        }
        self.require_failure_outcome(tail)?;
        self.frame
            .mark_failed(step)
            .map_err(|e| invalid(step, e.to_string()))?;
        route_action_failure(self.plan, &mut self.frame, step)?;
        self.action = None;
        self.active = None;
        Ok(())
    }

    /// The deadline of a timed wait or ask that the next row schedules. It changes
    /// no replayed state; a row that names no such schedule is refused.
    pub(super) fn suspension_deadline(
        &self,
        step: StepIdx,
        seq: crate::EventSeq,
        schedule_seq: crate::EventSeq,
    ) -> RecoveryResult<()> {
        let suspended = matches!(
            self.active.as_ref(),
            Some((active, ReplayAction::Suspended {
                kind: SuspensionKind::WaitUntil
                    | SuspensionKind::WaitEvent
                    | SuspensionKind::AskPending,
                ..
            })) if *active == step
        );
        if !suspended || seq.get().checked_add(1) != Some(schedule_seq.get()) {
            return Err(invalid(step, "suspension deadline without its schedule"));
        }
        Ok(())
    }

    pub(super) fn wait_scheduled(&mut self, step: StepIdx, attempt: u16) -> RecoveryResult<()> {
        let (active, action) = self
            .active
            .as_ref()
            .ok_or_else(|| invalid(step, "wait schedule without active step"))?;
        if *active != step
            || !matches!(
                action,
                ReplayAction::Suspended {
                    kind: SuspensionKind::WaitUntil | SuspensionKind::WaitEvent,
                    ..
                }
            )
            || attempt == 0
            || self.waiting.is_some()
        {
            return Err(invalid(step, "wait schedule authority mismatch"));
        }
        self.frame
            .mark_waiting(step)
            .map_err(|e| invalid(step, e.to_string()))?;
        self.waiting = Some((step, attempt));
        Ok(())
    }

    pub(super) fn wait_resolved(&mut self, step: StepIdx, attempt: u16) -> RecoveryResult<()> {
        if self.waiting != Some((step, attempt)) {
            return Err(invalid(step, "wait resolution differs from schedule"));
        }
        let next = self
            .plan
            .node(step)
            .and_then(|node| node.routing.next.step())
            .ok_or_else(|| invalid(step, "wait resolution missing next step"))?;
        self.frame
            .mark_running(step)
            .and_then(|()| self.frame.mark_succeeded(step))
            .and_then(|()| self.frame.set_pc(next))
            .map_err(|e| invalid(step, e.to_string()))?;
        self.waiting = None;
        self.active = None;
        Ok(())
    }

    pub(super) fn scheduled_ask(&mut self, step: StepIdx) -> RecoveryResult<()> {
        if !matches!(self.active.as_ref(), Some((active, ReplayAction::Suspended { step: suspended, kind: SuspensionKind::AskPending })) if *active == step && *suspended == step)
            || self.ask.is_some()
        {
            return Err(invalid(step, "Ask schedule without suspension"));
        }
        let ask = self
            .plan
            .node(step)
            .ok_or_else(|| invalid(step, "Ask node missing"))?;
        let resume = ask
            .routing
            .next
            .step()
            .ok_or_else(|| invalid(step, "Ask resume missing"))?;
        let Some(K::AskResume { answer }) = self.plan.node(resume).map(|node| &node.kind) else {
            return Err(invalid(step, "Ask resume authority missing"));
        };
        self.frame
            .mark_asking(step)
            .map_err(|e| invalid(step, e.to_string()))?;
        self.ask = Some((step, resume, *answer));
        Ok(())
    }

    pub(super) fn timed_out_ask(&mut self, step: StepIdx) -> RecoveryResult<()> {
        let (ask, _, _) = self
            .ask
            .ok_or_else(|| invalid(step, "Ask timeout without schedule"))?;
        if ask != step
            || !matches!(self.plan.node(step).map(|node| &node.kind),
                Some(K::Ask { timeout_slot, .. }) if timeout_slot.slot().is_some())
            || self.answered
            || !matches!(
                self.active.as_ref(),
                Some((active, ReplayAction::Suspended {
                    kind: SuspensionKind::AskPending,
                    ..
                })) if *active == step
            )
        {
            return Err(invalid(step, "Ask timeout authority mismatch"));
        }
        self.frame
            .mark_running(step)
            .and_then(|()| self.frame.mark_failed(step))
            .map_err(|e| invalid(step, e.to_string()))?;
        self.ask = None;
        self.expired_ask = Some(step);
        self.active = None;
        Ok(())
    }

    pub(super) fn answered_ask(&mut self, step: StepIdx) -> RecoveryResult<()> {
        let (ask, resume, slot) = self
            .ask
            .ok_or_else(|| invalid(step, "Ask answer without schedule"))?;
        let (value, taint) = self
            .answer
            .take()
            .ok_or_else(|| invalid(step, "Ask answer payload missing"))?;
        if ask != step || self.answered {
            return Err(invalid(step, "Ask answer authority mismatch"));
        }
        self.frame
            .write_slot_with_taint(slot, value, taint)
            .map_err(|e| invalid(step, e.to_string()))?;
        self.frame
            .mark_running(step)
            .and_then(|()| self.frame.mark_succeeded(step))
            .and_then(|()| self.frame.set_pc(resume))
            .map_err(|e| invalid(step, e.to_string()))?;
        self.answered = true;
        Ok(())
    }
}

fn route_action_failure(
    plan: &CompiledWorkflow,
    frame: &mut RunFrame,
    failed: StepIdx,
) -> RecoveryResult<()> {
    let node = plan
        .node(failed)
        .ok_or_else(|| invalid(failed, "failed action node missing"))?;
    let Some(handler) = node.routing.error.handler() else {
        return Ok(());
    };
    if let Some(slot) = plan.resolved_error_slot(node) {
        frame
            .write_slot(slot, SlotValue::I64(i64::from(failed.get())))
            .map_err(|error| invalid(failed, error.to_string()))?;
    }
    vb_core::engine::abandon_together_scopes(plan, frame, failed, handler)
        .map_err(|error| invalid(failed, error.to_string()))?;
    frame
        .set_pc(handler)
        .map_err(|error| invalid(failed, error.to_string()))
}
