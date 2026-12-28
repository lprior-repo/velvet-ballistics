use crate::{RuntimeError, RuntimeResult};
use vb_core::{ActionId, ActionTicket, CompiledNodeKind, CompiledWorkflow, RunId, StepIdx};
use vb_storage::JournalEvent;

#[path = "immediate_retry/succession.rs"]
mod succession;
use succession::Attempt;

struct FailedAction<'a> {
    run: RunId,
    step: StepIdx,
    action: ActionId,
    action_attempt: u16,
    prefix: &'a [JournalEvent],
    tail: &'a [JournalEvent],
}

pub(super) fn validate(events: &[JournalEvent], workflow: &CompiledWorkflow) -> RuntimeResult<()> {
    let Some(failed) = latest_failed_action(events) else {
        return Ok(());
    };
    let Some(ticket) = remaining_immediate_retry(&failed, workflow)? else {
        return Ok(());
    };
    if selected_failure_outcome(&failed, workflow, ticket) {
        return Ok(());
    }
    Err(RuntimeError::RecoveryCannotResume {
        reason: String::from("immediate_retry_decision_missing"),
    })
}

fn latest_failed_action(events: &[JournalEvent]) -> Option<FailedAction<'_>> {
    events.iter().enumerate().rev().find_map(|(index, event)| {
        let JournalEvent::ActionFailedEvent {
            run,
            step,
            action,
            attempt,
            ..
        } = event
        else {
            return None;
        };
        Some(FailedAction {
            run: *run,
            step: *step,
            action: *action,
            action_attempt: *attempt,
            prefix: events.get(..index)?,
            tail: events.get(index.checked_add(1)?..)?,
        })
    })
}

fn remaining_immediate_retry(
    failed: &FailedAction<'_>,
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

fn matching_schedule(failed: &FailedAction<'_>) -> Option<ActionTicket> {
    failed.prefix.iter().rev().find_map(|event| match event {
        JournalEvent::ActionScheduledTicket { run, ticket, .. }
            if *run == failed.run
                && ticket.run == failed.run
                && ticket.step == failed.step
                && ticket.action == failed.action
                && ticket.attempt == failed.action_attempt =>
        {
            Some(*ticket)
        }
        _ => None,
    })
}

fn selected_failure_outcome(
    failed: &FailedAction<'_>,
    workflow: &CompiledWorkflow,
    ticket: ActionTicket,
) -> bool {
    let mut tail = failed
        .tail
        .iter()
        .filter(|event| !vb_storage::recovery::complete_scalar::keeps_position(event));
    match tail.next() {
        Some(JournalEvent::RunFailedEvent { run, attempt, .. }) => {
            *run == failed.run && *attempt == ticket.run_attempt
        }
        Some(JournalEvent::StepStarted {
            run, step, attempt, ..
        }) => {
            *run == failed.run
                && *attempt == ticket.run_attempt
                && (crate::recovery::handler_route_for_failure(workflow, failed.step)
                    .is_some_and(|route| route.handler == *step)
                    || selected_retry_ticket(failed, ticket, *step, tail.next()))
        }
        _ => false,
    }
}

/// The row behind the start is the next attempt of the action that failed.
fn selected_retry_ticket(
    failed: &FailedAction<'_>,
    previous: ActionTicket,
    step: StepIdx,
    following: Option<&JournalEvent>,
) -> bool {
    matches!(following, Some(JournalEvent::ActionScheduledTicket { run, ticket, .. })
        if step == failed.step
            && *run == failed.run
            && succession::follows(attempt_of(&previous), attempt_of(ticket)))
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
    use super::validate;
    use crate::RuntimeError;
    use vb_core::workflow::{
        CompiledNode, CompiledNodeKind, CompiledRetryPolicy, CompiledWorkflow, ErrorRouting,
        NodeContinuation, NodeOutput, NodeRouting, ResourceContract, WorkflowParts,
    };
    use vb_core::{ActionId, ActionTicket, RunId, SeqNo, SlotIdx, StepIdx, WorkflowDigest};
    use vb_storage::{EventSeq, JournalEvent};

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
