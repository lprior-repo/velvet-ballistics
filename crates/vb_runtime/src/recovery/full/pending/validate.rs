mod recovery_pending_layout;

use recovery_pending_layout::Abi;
use vb_core::action::{ActionTicket, action_ticket_has_valid_key};
use vb_core::ids::{ActionId, RunId, SlotIdx, WorkflowDigest};
use vb_core::{CompiledNodeKind, CompiledWorkflow};
use vb_storage::recovery::RecoveredPendingAction;

use super::events::PendingActionTicketEvent;
use super::pending_authority;
use crate::{RuntimeError, RuntimeResult};

pub(super) fn validate_pending_action_ticket_event(
    expected_run: RunId,
    entry: &RecoveredPendingAction,
    event: PendingActionTicketEvent,
    workflow: &CompiledWorkflow,
    expected_action_abi_digests: &[(ActionId, WorkflowDigest)],
) -> RuntimeResult<()> {
    if !pending_authority::permits(
        expected_run.get(),
        event.run.get(),
        event.ticket.run.get(),
        event.ticket.run_attempt,
        event.ticket.attempt,
        event.ticket.capacity,
    ) || event.ticket.step != entry.step
        || event.ticket.action != entry.action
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
    let layout = workflow.node(ticket.step).and_then(|node| match node.kind {
        CompiledNodeKind::Do { action, input } => node
            .output
            .slot()
            .map(|output| (action.get(), input.get(), output.get())),
        _ => None,
    });
    if recovery_pending_layout::slots(layout, ticket.action.get(), input.get(), output.get()) {
        Ok(())
    } else {
        Err(cannot_resume_error("pending_actions"))
    }
}

pub(super) fn validate_pending_action_abi(
    action: ActionId,
    found: WorkflowDigest,
    expected_action_abi_digests: &[(ActionId, WorkflowDigest)],
) -> RuntimeResult<()> {
    let found_zero = found.as_bytes() == [0u8; 32];
    let expected = if found_zero {
        None
    } else {
        expected_action_abi_digest(action, expected_action_abi_digests)
            .map(|pin| (pin.as_bytes() != [0u8; 32], pin == found))
    };
    match recovery_pending_layout::abi(found_zero, expected) {
        Abi::Missing => Err(cannot_resume_error("action_abi_digests_missing")),
        Abi::Mismatch => Err(cannot_resume_error("action_abi_digest_mismatch")),
        Abi::Match => Ok(()),
    }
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

#[cfg(test)]
mod layout_tests;
