//! Pending-action ticket validation against workflow nodes and ABI digests.

use vb_core::action::{ActionTicket, action_ticket_has_valid_key};
use vb_core::ids::{ActionId, RunId, SlotIdx, WorkflowDigest};
use vb_core::workflow::NodeOutput;
use vb_core::{CompiledNodeKind, CompiledWorkflow};
use vb_storage::recovery::RecoveredPendingAction;

use super::events::PendingActionTicketEvent;
use crate::{RuntimeError, RuntimeResult};

pub(super) fn validate_pending_action_ticket_event(
    expected_run: RunId,
    entry: &RecoveredPendingAction,
    event: PendingActionTicketEvent,
    workflow: &CompiledWorkflow,
    expected_action_abi_digests: &[(ActionId, WorkflowDigest)],
) -> RuntimeResult<()> {
    if event.run != expected_run
        || event.ticket.run != event.run
        || event.ticket.step != entry.step
        || event.ticket.action != entry.action
        || event.ticket.run_attempt == 0
        || event.ticket.attempt == 0
        || event.ticket.capacity == 0
        || event.ticket.attempt > event.ticket.capacity
        || !action_ticket_has_valid_key(event.ticket)
    {
        return Err(cannot_resume_error("pending_actions"));
    }
    validate_pending_action_slots(event.ticket, event.input, event.output, workflow)?;
    validate_pending_action_abi(
        event.ticket.action,
        event.action_abi_digest,
        expected_action_abi_digests,
    )
}

fn validate_pending_action_slots(
    ticket: ActionTicket,
    input: SlotIdx,
    output: SlotIdx,
    workflow: &CompiledWorkflow,
) -> RuntimeResult<()> {
    let Some(node) = workflow.node(ticket.step) else {
        return Err(cannot_resume_error("pending_actions"));
    };
    match node.kind {
        CompiledNodeKind::Do {
            action,
            input: expected_input,
        } if action == ticket.action
            && expected_input == input
            && node.output == NodeOutput::Slot(output) =>
        {
            Ok(())
        }
        _ => Err(cannot_resume_error("pending_actions")),
    }
}

pub(super) fn validate_pending_action_abi(
    action: ActionId,
    found: WorkflowDigest,
    expected_action_abi_digests: &[(ActionId, WorkflowDigest)],
) -> RuntimeResult<()> {
    if found.as_bytes() == [0u8; 32] {
        return Err(cannot_resume_error("action_abi_digests_missing"));
    }
    let Some(expected) = expected_action_abi_digest(action, expected_action_abi_digests) else {
        return Err(cannot_resume_error("action_abi_digests_missing"));
    };
    if expected.as_bytes() == [0u8; 32] || expected != found {
        return Err(cannot_resume_error("action_abi_digest_mismatch"));
    }
    Ok(())
}

fn expected_action_abi_digest(
    action: ActionId,
    expected_action_abi_digests: &[(ActionId, WorkflowDigest)],
) -> Option<WorkflowDigest> {
    expected_action_abi_digests.iter().find_map(
        |(id, digest)| {
            if *id == action { Some(*digest) } else { None }
        },
    )
}

pub(super) fn cannot_resume_error(reason: &'static str) -> RuntimeError {
    RuntimeError::RecoveryCannotResume {
        reason: String::from(reason),
    }
}
