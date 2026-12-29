#![forbid(unsafe_code)]

use super::{Driver, K, invalid};
use crate::JournalEvent as E;
use crate::recovery::RecoveryResult;
use crate::recovery::types::RecoveryError;
#[path = "events/admission.rs"]
mod admission;
#[path = "events/prefix_barrier.rs"]
mod prefix_barrier;
#[path = "events/recovery_replay_step_limit.rs"]
mod recovery_replay_step_limit;
#[path = "events/row_sequence.rs"]
mod row_sequence;

impl Driver<'_> {
    pub(super) fn apply_bound_event(&mut self, event: &E) -> RecoveryResult<()> {
        self.refuse_unproven_checkpoint()?;
        match self.failure.take() {
            Some(failure) => self.apply_behind_failure(failure, event),
            None => self.apply_settled_event(event),
        }
    }

    pub(in crate::recovery::complete_scalar) fn apply_settled_event(
        &mut self,
        event: &E,
    ) -> RecoveryResult<()> {
        self.settle_outcome(event)?;
        self.apply_row(event)
    }

    pub(in crate::recovery::complete_scalar) fn apply_row(
        &mut self,
        event: &E,
    ) -> RecoveryResult<()> {
        self.validate_sequence(event)?;
        self.close_admission_prefix(event);
        self.dispatch_event(event)?;
        self.validate_step_budget()
    }

    fn close_admission_prefix(&mut self, event: &E) {
        let header = matches!(
            event,
            E::RunAccepted { .. }
                | E::RunAdmission { .. }
                | E::RunAdmissionBudget { .. }
                | E::CompatibilityDecisionEvent { .. }
                | E::TenantAdmissionEvent { .. }
                | E::RunBudgetOriginEvent { .. }
        );
        self.admission_prefix_closed =
            prefix_barrier::after_row(self.admission_prefix_closed, header);
    }

    pub(in crate::recovery::complete_scalar) fn validate_sequence(
        &mut self,
        event: &E,
    ) -> RecoveryResult<()> {
        let seq = event.seq().get();
        if !row_sequence::follows(event.run_id() == self.run_id, self.previous_seq, seq) {
            return Err(invalid(self.frame.pc(), "incomplete bound event sequence"));
        }
        self.previous_seq = Some(seq);
        Ok(())
    }

    fn dispatch_event(&mut self, event: &E) -> RecoveryResult<()> {
        match event {
            E::RunResumed { .. }
                if self.accepted
                    && self.admitted
                    && self.started
                    && !self.finished
                    && !self.terminal =>
            {
                Ok(())
            }
            E::RunAccepted { .. }
            | E::RunAdmission { .. }
            | E::RunAdmissionBudget { .. }
            | E::RunContinuation { .. }
            | E::CompatibilityDecisionEvent { .. }
            | E::TenantAdmissionEvent { .. }
            | E::RunBudgetOriginEvent { .. }
            | E::PolicyDecisionEvent { .. }
            | E::GateOpenedEvent { .. }
            | E::GateDecisionEvent { .. }
            | E::GateOpenedBoundEvent { .. }
            | E::GateDecisionBoundEvent { .. } => self.apply_admission_event(event),
            E::RetryCheckpoint { attempt, step, .. } if self.accepted => {
                self.rewind(*attempt, *step)
            }
            E::StepStarted { .. }
            | E::SlotWrittenEvent { .. }
            | E::StepSucceeded { .. }
            | E::StepFailed { .. }
            | E::AskScheduledEvent { .. }
            | E::AskAnsweredEvent { .. }
            | E::AskTimedOutEvent { .. }
            | E::SuspensionDeadlineEvent { .. }
            | E::ActionFailedEvent { .. }
            | E::RunFailedEvent { .. } => self.apply_execution_event(event),
            E::ActionScheduledTicket { .. } | E::ActionCompletedEnvelope { .. } => {
                self.apply_action_event(event)
            }
            E::WaitResolvedEvent { step, attempt, .. }
                if self.settled_retry_fence.is_some()
                    && self.retry_ticket.is_some_and(|ticket| {
                        ticket.step == *step && ticket.run_attempt == *attempt
                    }) =>
            {
                Ok(())
            }
            E::WaitScheduledEvent { .. } | E::WaitResolvedEvent { .. } => {
                self.apply_wait_event(event)
            }
            E::RunFinished { .. } => self.apply_finished_event(event),
            _ => Err(self.unsupported_event(event)),
        }
    }

    fn apply_execution_event(&mut self, event: &E) -> RecoveryResult<()> {
        match event {
            E::StepStarted { step, attempt, .. }
                if self.accepted && self.admitted && *attempt > 0 =>
            {
                self.started = true;
                self.start_attempt(*step, *attempt)?;
                self.start(*step)
            }
            E::SlotWrittenEvent {
                run,
                seq,
                slot,
                value,
                extra,
                ..
            } => self.capture(*run, *seq, *slot, value.as_deref(), extra.as_deref()),
            E::StepSucceeded { step, output, .. } => self.succeeded(*step, *output),
            E::StepFailed { step, .. } => self.failed(*step),
            E::SuspensionDeadlineEvent {
                seq,
                step,
                schedule_seq,
                ..
            } => self.suspension_deadline(*step, *seq, *schedule_seq),
            E::AskScheduledEvent { step, .. } => self.scheduled_ask(*step),
            E::AskAnsweredEvent { step, .. } => self.answered_ask(*step),
            E::AskTimedOutEvent { step, .. } => self.timed_out_ask(*step),
            E::ActionFailedEvent {
                step,
                action,
                attempt,
                ..
            } => self.action_failed(*step, *action, *attempt),
            E::RunFailedEvent { attempt, .. } if self.active.is_none() => {
                self.fail_attempt(*attempt)
            }
            _ => Err(self.unsupported_event(event)),
        }
    }

    fn apply_action_event(&mut self, event: &E) -> RecoveryResult<()> {
        match event {
            E::ActionScheduledTicket {
                ticket,
                input,
                output,
                action_abi_digest,
                ..
            } => self.scheduled_action(*ticket, *input, *output, *action_abi_digest),
            E::ActionCompletedEnvelope {
                ticket,
                outcome,
                output,
                value,
                taint,
                value_digest,
                encoded_len,
                action_abi_digest,
                ..
            } => self.completed_action(super::super::action_complete::ActionCompletion {
                ticket: *ticket,
                outcome: *outcome,
                output: *output,
                value,
                taint: *taint,
                value_digest,
                encoded_len: *encoded_len,
                abi_digest: *action_abi_digest,
            }),
            _ => Err(self.unsupported_event(event)),
        }
    }

    fn apply_wait_event(&mut self, event: &E) -> RecoveryResult<()> {
        match event {
            E::WaitScheduledEvent { step, attempt, .. } => {
                if let Some(K::WaitUntil { deadline_slot }) =
                    self.plan.node(*step).map(|node| &node.kind)
                {
                    // A dynamic answer or action result can supply the deadline.
                    let deadline = self
                        .frame
                        .read_slot(*deadline_slot)
                        .map_err(|e| invalid(*step, e.to_string()))?;
                    vb_core::engine::suspension::validate_numeric(*deadline, "deadline")
                        .map_err(|e| invalid(*step, e.to_string()))?;
                }
                self.wait_scheduled(*step, *attempt)
            }
            E::WaitResolvedEvent { step, attempt, .. } => self.wait_resolved(*step, *attempt),
            _ => Err(self.unsupported_event(event)),
        }
    }

    fn apply_finished_event(&mut self, event: &E) -> RecoveryResult<()> {
        let E::RunFinished { result, .. } = event else {
            return Err(self.unsupported_event(event));
        };
        if !self.finished || self.terminal || self.active.is_some() {
            return Err(self.unsupported_event(event));
        }
        let Some(K::Finish { result: expected }) =
            self.plan.node(self.frame.pc()).map(|node| &node.kind)
        else {
            return Err(invalid(self.frame.pc(), "terminal without Finish node"));
        };
        if expected != result {
            return Err(invalid(
                self.frame.pc(),
                "terminal result differs from Finish node",
            ));
        }
        self.frame
            .read_slot(*result)
            .map_err(|error| invalid(self.frame.pc(), error.to_string()))?;
        self.terminal = true;
        Ok(())
    }

    fn validate_step_budget(&self) -> RecoveryResult<()> {
        if !recovery_replay_step_limit::within(self.frame.executed(), self.max_total_steps) {
            return Err(invalid(
                self.frame.pc(),
                "bound trace exceeds workflow step budget",
            ));
        }
        Ok(())
    }

    pub(super) fn unsupported_event(&self, event: &E) -> RecoveryError {
        unsupported_kind(self.frame.pc(), event.record_kind())
    }
}

pub(in crate::recovery::complete_scalar) fn unsupported_kind(
    step: vb_core::StepIdx,
    kind: crate::RecordKind,
) -> RecoveryError {
    invalid(
        step,
        format!("unsupported or out-of-order bound event {kind:?}"),
    )
}

#[cfg(test)]
#[path = "events/barrier_tests.rs"]
mod barrier_tests;

#[cfg(test)]
#[path = "events/step_limit_tests.rs"]
mod step_limit_tests;
