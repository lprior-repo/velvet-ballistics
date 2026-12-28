#![forbid(unsafe_code)]

use super::attempt_kernel::{self, AttemptRow};
use crate::recovery::RecoveredRetainedInputs;
use crate::recovery::RecoveredRunBoundary;
use crate::{RuntimeError, RuntimeResult};
use vb_core::{CompiledNodeKind, CompiledWorkflow, RunFrame, SlotValue, StepIdx};
use vb_storage::JournalEvent;

pub(super) fn validate_owned_run_attempts(
    events: &[JournalEvent],
    workflow: &CompiledWorkflow,
    retained: &RecoveredRetainedInputs,
) -> RuntimeResult<()> {
    if !owned_replay_candidate(workflow, retained) && !selected_scalar_retry(events, workflow) {
        return Ok(());
    }
    RunAttemptAuthority::validate(events)
}

fn selected_scalar_retry(events: &[JournalEvent], workflow: &CompiledWorkflow) -> bool {
    if matches!(
        events
            .iter()
            .rev()
            .find(|event| !matches!(event, JournalEvent::RunResumed { .. })),
        Some(JournalEvent::ActionFailedEvent { .. })
    ) {
        return false;
    }
    events.iter().any(|event| matches!(event, JournalEvent::ActionScheduledTicket { ticket, .. }
        if ticket.attempt > 1 && workflow.node(ticket.step).is_some_and(|node|
            matches!(node.kind, CompiledNodeKind::Do { .. }) && node.retry.is_some_and(|policy| policy.delay_ms == 0))))
}

pub(super) fn validate_pending_action_capacity(
    boundary: RecoveredRunBoundary,
    workflow: &CompiledWorkflow,
    frame: Option<&RunFrame>,
) -> RuntimeResult<()> {
    let Some(pending) = boundary.pending_action_ticket() else {
        return Ok(());
    };
    let ticket = pending.ticket();
    let expected = expected_action_capacity(ticket.step, workflow, frame)?;
    if ticket.capacity != expected {
        return Err(action_capacity_mismatch());
    }
    Ok(())
}

fn expected_action_capacity(
    step: StepIdx,
    workflow: &CompiledWorkflow,
    frame: Option<&RunFrame>,
) -> RuntimeResult<u16> {
    let node = workflow.node(step).ok_or_else(action_capacity_mismatch)?;
    if let Some(policy) = node.retry {
        return Ok(policy.max_attempts);
    }
    retry_check_capacity(node, workflow, frame)
}

fn retry_check_capacity(
    node: &vb_core::workflow::CompiledNode,
    workflow: &CompiledWorkflow,
    frame: Option<&RunFrame>,
) -> RuntimeResult<u16> {
    let Some(value) = retry_policy_value(node, workflow, frame)? else {
        return Ok(1);
    };
    u16::try_from(value)
        .ok()
        .filter(|capacity| *capacity > 0)
        .ok_or_else(action_capacity_mismatch)
}

fn retry_policy_value(
    node: &vb_core::workflow::CompiledNode,
    workflow: &CompiledWorkflow,
    frame: Option<&RunFrame>,
) -> RuntimeResult<Option<i64>> {
    let Some(next) = node
        .routing
        .next
        .step()
        .and_then(|step| workflow.node(step))
    else {
        return Ok(None);
    };
    let CompiledNodeKind::RetryCheck { policy_slot, .. } = &next.kind else {
        return Ok(None);
    };
    let value = frame
        .ok_or_else(action_capacity_mismatch)?
        .read_slot(*policy_slot)
        .map_err(|_| action_capacity_mismatch())?;
    let SlotValue::I64(value) = *value else {
        return Err(action_capacity_mismatch());
    };
    Ok(Some(value))
}

fn owned_replay_candidate(workflow: &CompiledWorkflow, retained: &RecoveredRetainedInputs) -> bool {
    let checkpoint = retained.store_checkpoint();
    vb_storage::recovery::is_owned_for_each_contract(workflow)
        || vb_storage::recovery::is_owned_input_replay_contract(
            workflow,
            retained.initial_inputs(),
            checkpoint.as_ref(),
        )
}

pub(super) struct RunAttemptAuthority;

impl RunAttemptAuthority {
    pub(super) fn validate(events: &[JournalEvent]) -> RuntimeResult<()> {
        let mut at = attempt_kernel::first();
        for event in events {
            at = attempt_kernel::follow(at, attempt_row(event)).ok_or_else(attempt_mismatch)?;
        }
        attempt_kernel::complete(at)
            .then_some(())
            .ok_or_else(attempt_mismatch)
    }
}

fn attempt_row(event: &JournalEvent) -> AttemptRow {
    match event {
        // The attempt of an action, not of its run.
        JournalEvent::ActionFailedEvent { .. } => AttemptRow::Carries(None),
        JournalEvent::RunFailedEvent { attempt, .. } => AttemptRow::Failed(*attempt),
        JournalEvent::RetryCheckpoint { attempt, .. } => AttemptRow::Granted(*attempt),
        JournalEvent::RunContinuation { carrier } => {
            AttemptRow::Runs(carrier.header().actual_attempt())
        }
        JournalEvent::StepStarted { attempt, .. } => AttemptRow::Runs(*attempt),
        _ => AttemptRow::Carries(event.attempt()),
    }
}

fn attempt_mismatch() -> RuntimeError {
    RuntimeError::RecoveryCannotResume {
        reason: String::from("run_attempt_authority_mismatch"),
    }
}

pub(super) fn action_capacity_mismatch() -> RuntimeError {
    RuntimeError::RecoveryCannotResume {
        reason: String::from("pending_action_capacity_mismatch"),
    }
}

#[cfg(test)]
mod tests {
    use super::{RunAttemptAuthority, attempt_mismatch};
    use vb_core::{ActionId, RunId, StepIdx};
    use vb_storage::{EventSeq, JournalEvent};

    fn action_failure(attempt: u16) -> JournalEvent {
        JournalEvent::ActionFailedEvent {
            run: RunId::new(1),
            seq: EventSeq::new(1),
            step: StepIdx::ZERO,
            action: ActionId::new(0),
            attempt,
        }
    }

    fn next_run_start() -> JournalEvent {
        JournalEvent::StepStarted {
            run: RunId::new(1),
            seq: EventSeq::new(3),
            step: StepIdx::ZERO,
            attempt: 2,
        }
    }

    #[test]
    fn action_failure_does_not_authorize_matching_next_run_epoch() {
        assert_eq!(
            RunAttemptAuthority::validate(&[action_failure(2), next_run_start()]),
            Err(attempt_mismatch())
        );
    }

    #[test]
    fn action_failure_breaks_run_failure_checkpoint_adjacency() {
        let events = [
            JournalEvent::RunFailedEvent {
                run: RunId::new(1),
                seq: EventSeq::ZERO,
                attempt: 1,
            },
            action_failure(1),
            JournalEvent::RetryCheckpoint {
                run: RunId::new(1),
                seq: EventSeq::new(2),
                attempt: 2,
                step: StepIdx::ZERO,
                payload_digest: [0; 32],
                payload: Vec::new(),
            },
            next_run_start(),
        ];
        assert_eq!(
            RunAttemptAuthority::validate(&events),
            Err(attempt_mismatch())
        );
    }
}

#[cfg(test)]
#[path = "attempts_model.rs"]
mod model;
