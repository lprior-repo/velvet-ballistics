#![forbid(unsafe_code)]

use super::{StepOrder, check_action_abi_digest_against_expected, replay_step_order_diverges};
use crate::JournalEvent;
use crate::recovery::hydrate_support::{
    verified_action_envelope_digest, verify_action_ticket_event,
};
use crate::recovery::types::{ActionReplayTracker, RecoveryError, RecoveryResult};
use vb_core::workflow::{CompiledWorkflow, plan_step_transition_allowed};
use vb_core::{ActionId, RunId, StepIdx, WorkflowDigest};

pub(super) fn dispatch_replay_event(
    prefix: &[JournalEvent],
    event: &JournalEvent,
    tracker: &mut ActionReplayTracker,
    require_schedule: bool,
    order: StepOrder<'_>,
    last_step: Option<StepIdx>,
    expected_action_abi_digests: &[(ActionId, WorkflowDigest)],
) -> RecoveryResult<Option<StepIdx>> {
    match event {
        JournalEvent::StepStarted {
            run, step, attempt, ..
        } => {
            if let (StepOrder::Plan(plan), None, [.., JournalEvent::RetryCheckpoint { .. }]) =
                (order, last_step, prefix)
            {
                return replay_redrive_start(prefix, plan, *run, *attempt, *step);
            }
            replay_step_started_event(*step, last_step, order, prefix, event)
        }
        JournalEvent::ActionCompletedEnvelope { .. } => {
            replay_action_completed_envelope_event(
                event,
                tracker,
                require_schedule,
                expected_action_abi_digests,
            )?;
            Ok(last_step)
        }
        JournalEvent::ActionScheduled { .. }
        | JournalEvent::ActionScheduledTicket { .. }
        | JournalEvent::ActionCompletedEvent { .. }
        | JournalEvent::ActionFailedEvent { .. } => {
            replay_action_event(event, tracker, expected_action_abi_digests)?;
            Ok(last_step)
        }
        _ => Ok(last_step),
    }
}

/// An operator retry starts at the failed step, not at the plan entry.
/// Only the adjacent failure and checkpoint can establish that first edge.
fn replay_redrive_start(
    prefix: &[JournalEvent],
    plan: &CompiledWorkflow,
    run: RunId,
    attempt: u16,
    step: StepIdx,
) -> RecoveryResult<Option<StepIdx>> {
    if let [
        prior @ ..,
        JournalEvent::RunFailedEvent {
            run: failed,
            attempt: previous,
            ..
        },
        JournalEvent::RetryCheckpoint {
            run: owner,
            attempt: next,
            step: target,
            payload_digest,
            payload,
            ..
        },
    ] = prefix
        && *failed == run
        && *owner == run
        && *next == attempt
        && previous.checked_add(1) == Some(attempt)
        && *target == step
        && plan.node(step).is_some()
        && blake3::hash(payload).as_bytes() == payload_digest
        && prior.iter().rev().find_map(|row| match row {
            JournalEvent::StepStarted {
                run, step, attempt, ..
            } => Some((*run, *step, *attempt)),
            _ => None,
        }) == Some((run, step, *previous))
    {
        return Ok(Some(step));
    }
    Err(RecoveryError::ReplayDivergence {
        step,
        detail: "retry start does not match the failed step and checkpoint".to_owned(),
    })
}

fn replay_step_started_event(
    step: StepIdx,
    last_step: Option<StepIdx>,
    order: StepOrder<'_>,
    prefix: &[JournalEvent],
    event: &JournalEvent,
) -> RecoveryResult<Option<StepIdx>> {
    let diverges = match (order, last_step) {
        (StepOrder::Monotonic, None) => false,
        (StepOrder::Plan(plan), None) => step != plan.entry(),
        (StepOrder::Monotonic, Some(_)) => replay_step_order_diverges(last_step, step),
        (StepOrder::Plan(plan), Some(previous)) => {
            !plan_step_transition_allowed(plan, previous, step)
                && !super::super::fallback::allows(plan, previous, prefix, event)
        }
    };
    if diverges {
        let detail = step_divergence_detail(step, last_step);
        return Err(RecoveryError::ReplayDivergence { step, detail });
    }
    Ok(Some(step))
}

fn step_divergence_detail(step: StepIdx, last_step: Option<StepIdx>) -> String {
    let step_number = step.get();
    match last_step.map(StepIdx::get) {
        None => {
            format!("the history starts at step {step_number}, not at the workflow's first step")
        }
        Some(previous) if step_number < previous => {
            format!("step {step_number} executed before previous step {previous}")
        }
        Some(previous) => {
            format!("step {step_number} is not a control successor of step {previous}")
        }
    }
}

fn replay_action_event(
    event: &JournalEvent,
    tracker: &mut ActionReplayTracker,
    expected_action_abi_digests: &[(ActionId, WorkflowDigest)],
) -> RecoveryResult<()> {
    match event {
        JournalEvent::ActionScheduled { action, step, .. } => {
            reject_if_resolved(tracker, *action, *step)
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
            check_action_abi_digest_against_expected(
                ticket.action,
                *action_abi_digest,
                expected_action_abi_digests,
            )?;
            tracker
                .mark_scheduled_ticket_effect(*ticket, *input, *output, *action_abi_digest)
                .map(|_| ())
        }
        JournalEvent::ActionCompletedEvent { action, step, .. } => {
            reject_if_resolved(tracker, *action, *step)?;
            tracker.mark_completed(*action, *step);
            Ok(())
        }
        JournalEvent::ActionFailedEvent { action, step, .. } => {
            reject_if_resolved(tracker, *action, *step)?;
            tracker.mark_failed(*action, *step);
            Ok(())
        }
        _ => Ok(()),
    }
}

fn replay_action_completed_envelope_event(
    event: &JournalEvent,
    tracker: &mut ActionReplayTracker,
    require_schedule: bool,
    expected_action_abi_digests: &[(ActionId, WorkflowDigest)],
) -> RecoveryResult<()> {
    let JournalEvent::ActionCompletedEnvelope {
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
    } = event
    else {
        return Ok(());
    };
    let verified_digest = verified_action_envelope_digest(
        *run,
        *ticket,
        *outcome,
        value,
        *encoded_len,
        *value_digest,
    )?;
    if require_schedule {
        tracker.require_scheduled_ticket(*ticket, *output, *action_abi_digest)?;
    }
    check_action_abi_digest_against_expected(
        ticket.action,
        *action_abi_digest,
        expected_action_abi_digests,
    )?;
    tracker.mark_completed_envelope(
        *ticket,
        *output,
        *encoded_len,
        *taint,
        verified_digest,
        *action_abi_digest,
    )
}

fn reject_if_resolved(
    tracker: &ActionReplayTracker,
    action: ActionId,
    step: StepIdx,
) -> RecoveryResult<()> {
    if tracker.is_resolved(action, step) {
        return Err(RecoveryError::NonIdempotentActionBlocked { action, step });
    }
    Ok(())
}
