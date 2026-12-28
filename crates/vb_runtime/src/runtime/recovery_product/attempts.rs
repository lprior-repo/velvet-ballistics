#![forbid(unsafe_code)]

use super::attempt_kernel::{self, Attempt, AttemptRow};
use crate::recovery::RecoveredRetainedInputs;
use crate::recovery::RecoveredRunBoundary;
use crate::recovery::readers::RowReader;
use crate::{RuntimeError, RuntimeResult};
use serde::{Deserialize, Serialize};
use vb_core::{CompiledNodeKind, CompiledWorkflow, RunFrame, SlotValue, StepIdx};
use vb_storage::JournalEvent;

/// The run attempts of the rows, and whether they hold a retry at once that a summary
/// cannot follow.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct OwnedAttemptRows {
    attempts: RunAttemptRows,
    selected_retry: bool,
}

impl OwnedAttemptRows {
    pub(super) fn push(&mut self, row: &JournalEvent, workflow: &CompiledWorkflow) {
        self.attempts.push(row);
        self.selected_retry |= is_selected_retry(row, workflow);
    }

    pub(super) fn validate(
        self,
        workflow: &CompiledWorkflow,
        retained: &RecoveredRetainedInputs,
    ) -> RuntimeResult<()> {
        if !owned_replay_candidate(workflow, retained) && !self.selected_retry {
            return Ok(());
        }
        self.attempts.validate()
    }
}

fn is_selected_retry(row: &JournalEvent, workflow: &CompiledWorkflow) -> bool {
    matches!(row, JournalEvent::ActionScheduledTicket { ticket, .. }
        if ticket.attempt > 1 && workflow.node(ticket.step).is_some_and(|node|
            matches!(node.kind, CompiledNodeKind::Do { .. }) && node.retry.is_some_and(|policy| policy.delay_ms == 0)))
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

/// The attempt that the rows put their run on. `None` behind a row that was not allowed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct RunAttemptRows(Option<Attempt>);

impl Default for RunAttemptRows {
    fn default() -> Self {
        Self(Some(attempt_kernel::first()))
    }
}

impl RunAttemptRows {
    pub(super) fn validate(self) -> RuntimeResult<()> {
        self.0
            .is_some_and(attempt_kernel::complete)
            .then_some(())
            .ok_or_else(attempt_mismatch)
    }
}

impl RowReader for RunAttemptRows {
    fn push(&mut self, row: &JournalEvent) {
        self.0 = self
            .0
            .and_then(|at| attempt_kernel::follow(at, attempt_row(row)));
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
    use super::{RunAttemptRows, attempt_mismatch};
    use crate::RuntimeResult;
    use crate::recovery::readers::read;
    use vb_core::{ActionId, RunId, StepIdx};
    use vb_storage::{EventSeq, JournalEvent};

    fn validate(rows: &[JournalEvent]) -> RuntimeResult<()> {
        read(RunAttemptRows::default(), rows).validate()
    }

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
            validate(&[action_failure(2), next_run_start()]),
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
            validate(&events),
            Err(attempt_mismatch())
        );
    }
}

#[cfg(test)]
#[path = "attempts_model.rs"]
mod model;
