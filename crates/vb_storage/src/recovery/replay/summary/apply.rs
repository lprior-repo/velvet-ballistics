#![forbid(unsafe_code)]

use crate::recovery::hydrate_support::verify_action_ticket_event;
use crate::recovery::types::{
    ActionReplayEffect, ActionReplayTracker, RecoveryError, RecoveryHydration, RecoveryResult,
    RecoveryRuntimeSummary, RecoveryTerminalState,
};
use crate::{EventSeq, JournalEvent};
use vb_core::{ActionId, RunId, StepIdx, workflow::plan_step_transition_allowed};

mod envelope;
pub(super) use envelope::ActionCompletionEnvelopeApply;

pub fn apply_summary_event(summary: &mut RecoveryRuntimeSummary, event: &JournalEvent) {
    match event {
        JournalEvent::RunContinuation { .. } => {}
        JournalEvent::RunAccepted { workflow, .. } => {
            summary.workflow = Some(*workflow);
        }
        JournalEvent::RunAdmission { .. }
        | JournalEvent::RunAdmissionBudget { .. }
        | JournalEvent::RetryCheckpoint { .. } => {}
        JournalEvent::StepStarted { .. } => {
            summary.steps_started = summary.steps_started.saturating_add(1);
        }
        JournalEvent::StepSucceeded { .. } => {
            summary.steps_succeeded = summary.steps_succeeded.saturating_add(1);
        }
        JournalEvent::StepFailed { .. } => {}
        JournalEvent::ActionScheduled { .. } => {
            summary.actions_scheduled = summary.actions_scheduled.saturating_add(1);
        }
        JournalEvent::ActionScheduledTicket { .. } => {
            summary.actions_scheduled = summary.actions_scheduled.saturating_add(1);
        }
        JournalEvent::ActionCompletedEvent { .. }
        | JournalEvent::ActionFailedEvent { .. }
        | JournalEvent::ActionAbandoned { .. } => {
            summary.actions_resolved = summary.actions_resolved.saturating_add(1);
        }
        JournalEvent::ActionCompletedEnvelope { .. } => {
            summary.actions_resolved = summary.actions_resolved.saturating_add(1);
            summary.steps_succeeded = summary.steps_succeeded.saturating_add(1);
            summary.slots_written = summary.slots_written.saturating_add(1);
        }
        JournalEvent::SlotWrittenEvent { .. } => {
            summary.slots_written = summary.slots_written.saturating_add(1);
        }
        JournalEvent::RetryTimerScheduled { .. }
        | JournalEvent::WaitScheduledEvent { .. }
        | JournalEvent::AskScheduledEvent { .. }
        | JournalEvent::RetryScheduledEvent { .. } => {
            summary.suspensions = summary.suspensions.saturating_add(1);
        }
        JournalEvent::AskAnsweredEvent { .. } => {}
        JournalEvent::WaitResolvedEvent { .. } => {}
        JournalEvent::AskTimedOutEvent { .. } => {
            summary.terminal = Some(RecoveryTerminalState::Failed);
        }
        JournalEvent::RunCancelled { .. } => {
            summary.terminal = Some(RecoveryTerminalState::Cancelled);
        }
        JournalEvent::RunKilled { .. } => {
            summary.terminal = Some(RecoveryTerminalState::Killed);
        }
        JournalEvent::RunFinished { result, .. } => {
            summary.terminal = Some(RecoveryTerminalState::Finished { result: *result });
        }
        JournalEvent::RunFailedEvent { .. } => {
            summary.terminal = Some(RecoveryTerminalState::Failed);
        }
        JournalEvent::RunResumed { .. }
        | JournalEvent::RunRetried { .. }
        | JournalEvent::RunAnswered { .. }
        | JournalEvent::PolicyDecisionEvent { .. }
        | JournalEvent::GateDecisionEvent { .. }
        | JournalEvent::GateOpenedEvent { .. }
        | JournalEvent::GateOpenedBoundEvent { .. }
        | JournalEvent::GateDecisionBoundEvent { .. } => {}
        JournalEvent::CompatibilityDecisionEvent { .. }
        | JournalEvent::TenantAdmissionEvent { .. }
        | JournalEvent::RunBudgetOriginEvent { .. }
        | JournalEvent::SuspensionDeadlineEvent { .. } => {}
    }
}

pub fn summarize_recovery_events(events: &[JournalEvent]) -> RecoveryResult<RecoveryHydration> {
    summarize(events, None)
}

pub fn summarize_with_workflow(
    events: &[JournalEvent],
    workflow: &vb_core::CompiledWorkflow,
) -> RecoveryResult<RecoveryHydration> {
    super::derive::reject_workflow_digest_mismatch(events, workflow.digest())?;
    summarize(events, Some(workflow))
}

fn summarize(
    events: &[JournalEvent],
    workflow: Option<&vb_core::CompiledWorkflow>,
) -> RecoveryResult<RecoveryHydration> {
    let Some(first) = events.first() else {
        return Err(RecoveryError::NoRecoveryData { run: RunId::new(0) });
    };
    let run = first.run_id();
    let mut summary = RecoveryRuntimeSummary {
        run,
        first_seq: first.seq(),
        last_seq: first.seq(),
        workflow: None,
        steps_started: 0,
        steps_succeeded: 0,
        actions_scheduled: 0,
        actions_resolved: 0,
        suspensions: 0,
        slots_written: 0,
        terminal: None,
    };
    let mut tracker = ActionReplayTracker::new();
    let mut last_step = None;
    for (i, event) in events.iter().enumerate() {
        if event.run_id() != run {
            return Err(RecoveryError::ReplayDivergence {
                step: StepIdx::ZERO,
                detail: "recovery summary received events for multiple runs".to_owned(),
            });
        }
        if event.seq() == EventSeq::MAX {
            return Err(RecoveryError::ReplayDivergence {
                step: StepIdx::ZERO,
                detail: format!(
                    "overflow sentinel sequence {} is not valid",
                    event.seq().get()
                ),
            });
        }
        let (prefix, _) = events.split_at(i);
        summary.last_seq = event.seq();
        if let JournalEvent::StepStarted { step, .. } = event {
            if let Some(workflow) = workflow {
                validate_step_transition(workflow, last_step, *step, prefix, event)?;
            }
            last_step = Some(*step);
        }
        tracker.observe_new_invocation(prefix, event, workflow);
        apply_summary_event_checked(&mut summary, event, &mut tracker)?;
    }

    Ok(RecoveryHydration::from_summary(summary))
}

fn validate_step_transition(
    workflow: &vb_core::CompiledWorkflow,
    previous: Option<StepIdx>,
    next: StepIdx,
    prefix: &[JournalEvent],
    event: &JournalEvent,
) -> RecoveryResult<()> {
    let allowed = match previous {
        None => next == workflow.entry(),
        Some(previous) => {
            plan_step_transition_allowed(workflow, previous, next)
                || super::super::fallback::allows(workflow, previous, prefix, event)
        }
    };
    if allowed {
        return Ok(());
    }

    let detail = match previous.map(StepIdx::get) {
        None => format!(
            "the history starts at step {}, not at the workflow's first step",
            next.get()
        ),
        Some(previous) if next.get() < previous => format!(
            "step {} executed before previous step {}",
            next.get(),
            previous
        ),
        Some(previous) => format!(
            "step {} is not a control successor of step {}",
            next.get(),
            previous
        ),
    };
    Err(RecoveryError::ReplayDivergence { step: next, detail })
}

fn apply_summary_event_checked(
    summary: &mut RecoveryRuntimeSummary,
    event: &JournalEvent,
    tracker: &mut ActionReplayTracker,
) -> RecoveryResult<()> {
    match event {
        JournalEvent::RetryTimerScheduled { timer, .. } => {
            tracker.authorize_retry(timer)?;
            apply_summary_event(summary, event);
            Ok(())
        }
        JournalEvent::ActionScheduled { action, step, .. } => {
            reject_resolved_summary_action(tracker, *action, *step)?;
            apply_summary_event(summary, event);
            Ok(())
        }
        JournalEvent::ActionScheduledTicket {
            run,
            ticket,
            input,
            output,
            action_abi_digest,
            ..
        } => {
            verify_action_ticket_event(*run, *ticket)?;
            let effect = tracker.mark_scheduled_ticket_effect(
                *ticket,
                *input,
                *output,
                *action_abi_digest,
            )?;
            if effect == ActionReplayEffect::Apply {
                apply_summary_event(summary, event);
            }
            Ok(())
        }
        JournalEvent::ActionAbandoned { ticket, .. } => {
            if !tracker.is_resolved(ticket.action, ticket.step) {
                tracker.mark_failed(ticket.action, ticket.step);
            }
            apply_summary_event(summary, event);
            Ok(())
        }
        JournalEvent::ActionCompletedEvent { action, step, .. } => {
            reject_resolved_summary_action(tracker, *action, *step)?;
            tracker.mark_completed(*action, *step);
            apply_summary_event(summary, event);
            Ok(())
        }
        JournalEvent::ActionFailedEvent {
            action,
            step,
            attempt,
            ..
        } => {
            reject_resolved_summary_action(tracker, *action, *step)?;
            tracker.require_failed_attempt_matches_schedule(*action, *step, *attempt)?;
            tracker.mark_failed(*action, *step);
            apply_summary_event(summary, event);
            Ok(())
        }
        JournalEvent::ActionCompletedEnvelope {
            run,
            ticket,
            output,
            outcome,
            value,
            encoded_len,
            taint,
            value_digest,
            action_abi_digest,
            ..
        } => {
            let verified_digest =
                crate::recovery::hydrate_support::verified_action_envelope_digest(
                    *run,
                    *ticket,
                    *outcome,
                    value,
                    *encoded_len,
                    *value_digest,
                )?;
            tracker.require_scheduled_ticket(*ticket, *output, *action_abi_digest)?;
            let effect = tracker.mark_completed_envelope_effect(
                *ticket,
                *output,
                *encoded_len,
                *taint,
                verified_digest,
                *action_abi_digest,
            )?;
            if effect == ActionReplayEffect::Apply {
                apply_summary_event(summary, event);
            }
            Ok(())
        }
        _ => {
            apply_summary_event(summary, event);
            Ok(())
        }
    }
}

fn reject_resolved_summary_action(
    tracker: &ActionReplayTracker,
    action: ActionId,
    step: StepIdx,
) -> RecoveryResult<()> {
    if tracker.is_resolved(action, step) {
        return Err(RecoveryError::NonIdempotentActionBlocked { action, step });
    }
    Ok(())
}

#[cfg(test)]
mod sequence_boundary_tests;

#[cfg(test)]
mod abandonment_tests;
