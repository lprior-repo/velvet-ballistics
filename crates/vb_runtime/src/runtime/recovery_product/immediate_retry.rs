use crate::{RuntimeError, RuntimeResult};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use vb_core::{ActionId, ActionTicket, CompiledNodeKind, CompiledWorkflow, RunId, StepIdx};
use vb_storage::JournalEvent;

#[path = "immediate_retry/decision_kernel.rs"]
mod decision_kernel;
#[path = "immediate_retry/succession.rs"]
mod succession;
use decision_kernel::{Decision, Row};
use succession::Attempt;

/// Whether the latest action failure that allows a retry at once was decided.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct ImmediateRetryRows {
    /// The newest ticket of each attempt of each action.
    tickets: BTreeMap<(StepIdx, ActionId, u16), ActionTicket>,
    failed: Option<FailedAction>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
struct FailedAction {
    run: RunId,
    step: StepIdx,
    action: ActionId,
    ticket: Option<ActionTicket>,
    decision: Decision,
}

impl ImmediateRetryRows {
    pub(super) fn push(&mut self, row: &JournalEvent, workflow: &CompiledWorkflow) {
        match row {
            JournalEvent::ActionFailedEvent {
                run,
                step,
                action,
                attempt,
                ..
            } => {
                let ticket = self.tickets.get(&(*step, *action, *attempt));
                self.failed = Some(FailedAction {
                    run: *run,
                    step: *step,
                    action: *action,
                    ticket: ticket.filter(|ticket| ticket.run == *run).copied(),
                    decision: Decision::Open,
                });
                return;
            }
            JournalEvent::ActionScheduledTicket { run, ticket, .. } if ticket.run == *run => {
                let key = (ticket.step, ticket.action, ticket.attempt);
                self.tickets.insert(key, *ticket);
            }
            _ => {}
        }
        if let Some(failed) = &mut self.failed {
            failed.decision = decision_kernel::after(failed.decision, failed.row(row, workflow));
        }
    }

    pub(super) fn validate(&self, workflow: &CompiledWorkflow) -> RuntimeResult<()> {
        let Some(failed) = &self.failed else {
            return Ok(());
        };
        if remaining_immediate_retry(failed, workflow)?.is_none()
            || decision_kernel::is_taken(failed.decision)
        {
            return Ok(());
        }
        Err(RuntimeError::RecoveryCannotResume {
            reason: String::from("immediate_retry_decision_missing"),
        })
    }
}

impl FailedAction {
    /// A row behind the failure, as far as it is about the ticket that failed.
    fn row(&self, row: &JournalEvent, workflow: &CompiledWorkflow) -> Row {
        if vb_storage::recovery::complete_scalar::keeps_position(row) {
            return Row::Bystander;
        }
        let Some(ticket) = self.ticket else {
            return Row::Other;
        };
        let same = |run, attempt| run == self.run && attempt == ticket.run_attempt;
        match row {
            JournalEvent::RunFailedEvent { run, attempt, .. } if same(*run, *attempt) => {
                Row::RunFailed
            }
            JournalEvent::StepStarted {
                run, step, attempt, ..
            } if same(*run, *attempt) => self.started(*step, workflow),
            JournalEvent::ActionScheduledTicket {
                run, ticket: next, ..
            } if *run == self.run
                && succession::follows(attempt_of(&ticket), attempt_of(next)) =>
            {
                Row::NextAttempt
            }
            _ => Row::Other,
        }
    }

    fn started(&self, step: StepIdx, workflow: &CompiledWorkflow) -> Row {
        let handler = crate::recovery::handler_route_for_failure(workflow, self.step);
        if handler.is_some_and(|route| route.handler == step) {
            Row::HandlerStarted
        } else if step == self.step {
            Row::StepRestarted
        } else {
            Row::Other
        }
    }

}

fn remaining_immediate_retry(
    failed: &FailedAction,
    workflow: &CompiledWorkflow,
) -> RuntimeResult<Option<ActionTicket>> {
    let Some(node) = workflow.node(failed.step) else {
        return Ok(None);
    };
    let Some(policy) = node.retry else {
        return Ok(None);
    };
    if policy.delay_ms != 0
        || !matches!(node.kind, CompiledNodeKind::Do { action, .. } if action == failed.action)
    {
        return Ok(None);
    }
    let Some(ticket) = matching_schedule(failed) else {
        return Ok(None);
    };
    if ticket.capacity != policy.max_attempts {
        return Err(super::attempts::action_capacity_mismatch());
    }
    Ok(vb_core::action::retry::can_advance(ticket.attempt, policy.max_attempts).then_some(ticket))
}

const fn matching_schedule(failed: &FailedAction) -> Option<ActionTicket> {
    failed.ticket
}

fn attempt_of(ticket: &ActionTicket) -> Attempt {
    Attempt {
        run: ticket.run.get(),
        step: ticket.step.get(),
        action: ticket.action.get(),
        run_attempt: ticket.run_attempt,
        attempt: ticket.attempt,
    }
}

#[cfg(test)]
mod tests {
    use super::ImmediateRetryRows;
    use crate::{RuntimeError, RuntimeResult};
    use vb_core::workflow::{
        CompiledNode, CompiledNodeKind, CompiledRetryPolicy, CompiledWorkflow, ErrorRouting,
        NodeContinuation, NodeOutput, NodeRouting, ResourceContract, WorkflowParts,
    };
    use vb_core::{ActionId, ActionTicket, RunId, SeqNo, SlotIdx, StepIdx, WorkflowDigest};
    use vb_storage::{EventSeq, JournalEvent};

    fn validate(events: &[JournalEvent], workflow: &CompiledWorkflow) -> RuntimeResult<()> {
        let mut rows = ImmediateRetryRows::default();
        for event in events {
            rows.push(event, workflow);
        }
        rows.validate(workflow)
    }

    fn immediate_retry_workflow() -> Result<CompiledWorkflow, vb_core::WorkflowError> {
        CompiledWorkflow::try_from_parts(WorkflowParts {
            semantic_source_identity: None,
            source_metadata: None,
            input_slots: Box::from([vb_core::CompiledInputSlot {
                slot: SlotIdx::ZERO,
                kind: vb_core::InputSlotKind::Any,
                constraint: vb_core::CompiledInputConstraint::required(),
            }]),
            name: Box::from("immediate_retry_test"),
            digest: WorkflowDigest::from_bytes([1; 32]),
            nodes: Box::from([CompiledNode {
                retry: Some(CompiledRetryPolicy {
                    max_attempts: 2,
                    delay_ms: 0,
                }),
                id: StepIdx::ZERO,
                output: NodeOutput::Slot(SlotIdx::ZERO),
                routing: NodeRouting {
                    next: NodeContinuation::End,
                    error: ErrorRouting::None,
                },
                kind: CompiledNodeKind::Do {
                    action: ActionId::new(0),
                    input: SlotIdx::ZERO,
                },
            }]),
            expressions: Box::new([]),
            accessors: Box::new([]),
            constants: Box::new([]),
            slot_count: 1,
            symbols_count: 0,
            entry: StepIdx::ZERO,
            step_names: Box::new([]),
            resource_contract: ResourceContract::DEFAULT,
        })
    }

    fn ticket(attempt: u16) -> ActionTicket {
        ActionTicket {
            run: RunId::new(1),
            step: StepIdx::ZERO,
            seq: SeqNo::new(u64::from(attempt)),
            action: ActionId::new(0),
            run_attempt: 1,
            attempt,
            idempotency_key: 7,
            capacity: 2,
            fencing_token: 1,
        }
    }

    #[test]
    fn immediate_retry_with_interleaved_run_resumed_is_accepted()
    -> Result<(), Box<dyn std::error::Error>> {
        let workflow = immediate_retry_workflow()?;
        let run = RunId::new(1);
        let events = [
            JournalEvent::ActionScheduledTicket {
                run,
                seq: EventSeq::new(0),
                ticket: ticket(1),
                input: SlotIdx::ZERO,
                output: SlotIdx::ZERO,
                action_abi_digest: WorkflowDigest::from_bytes([2; 32]),
            },
            JournalEvent::ActionFailedEvent {
                run,
                seq: EventSeq::new(1),
                step: StepIdx::ZERO,
                action: ActionId::new(0),
                attempt: 1,
            },
            JournalEvent::RunResumed {
                run,
                seq: EventSeq::new(2),
                timestamp: vb_core::UtcTimestamp::UNIX_EPOCH,
            },
            JournalEvent::StepStarted {
                run,
                seq: EventSeq::new(3),
                step: StepIdx::ZERO,
                attempt: 1,
            },
            JournalEvent::ActionScheduledTicket {
                run,
                seq: EventSeq::new(4),
                ticket: ticket(2),
                input: SlotIdx::ZERO,
                output: SlotIdx::ZERO,
                action_abi_digest: WorkflowDigest::from_bytes([2; 32]),
            },
        ];
        validate(&events, &workflow)?;
        Ok(())
    }

    #[test]
    fn immediate_retry_missing_rescheduled_ticket_after_run_resumed_is_rejected()
    -> proptest::test_runner::TestCaseResult {
        let workflow = immediate_retry_workflow()?;
        let run = RunId::new(1);
        let events = [
            JournalEvent::ActionScheduledTicket {
                run,
                seq: EventSeq::new(0),
                ticket: ticket(1),
                input: SlotIdx::ZERO,
                output: SlotIdx::ZERO,
                action_abi_digest: WorkflowDigest::from_bytes([2; 32]),
            },
            JournalEvent::ActionFailedEvent {
                run,
                seq: EventSeq::new(1),
                step: StepIdx::ZERO,
                action: ActionId::new(0),
                attempt: 1,
            },
            JournalEvent::RunResumed {
                run,
                seq: EventSeq::new(2),
                timestamp: vb_core::UtcTimestamp::UNIX_EPOCH,
            },
            JournalEvent::StepStarted {
                run,
                seq: EventSeq::new(3),
                step: StepIdx::ZERO,
                attempt: 1,
            },
        ];
        proptest::prop_assert_eq!(
            validate(&events, &workflow),
            Err(RuntimeError::RecoveryCannotResume {
                reason: String::from("immediate_retry_decision_missing"),
            })
        );
        Ok(())
    }
}
