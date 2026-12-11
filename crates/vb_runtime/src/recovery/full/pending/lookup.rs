//! Pending-action ticket lookup from journal events.

use vb_core::CompiledWorkflow;
use vb_core::ids::{ActionId, RunId, WorkflowDigest};
use vb_storage::recovery::RecoveredPendingAction;

use super::super::RecoveredPendingActionTicket;
use super::events::{PendingActionEventEffect, pending_action_event_effect};
use super::validate::{cannot_resume_error, validate_pending_action_abi};
use crate::RuntimeResult;

pub(crate) fn validate_replayed_action_abi_events(
    events: &[vb_storage::JournalEvent],
    expected_action_abi_digests: &[(ActionId, WorkflowDigest)],
) -> RuntimeResult<()> {
    for event in events {
        let (action, found) = match event {
            vb_storage::JournalEvent::ActionScheduledTicket {
                ticket,
                action_abi_digest,
                ..
            }
            | vb_storage::JournalEvent::ActionCompletedEnvelope {
                ticket,
                action_abi_digest,
                ..
            } => (ticket.action, *action_abi_digest),
            _ => continue,
        };
        validate_pending_action_abi(action, found, expected_action_abi_digests)?;
    }
    Ok(())
}

/// Returns the single durable pending-action ticket needed by live recovery.
pub(crate) fn pending_action_ticket_from_events(
    seed: &vb_storage::recovery::RecoveryFrameSeed,
    events: &[vb_storage::JournalEvent],
    workflow: &CompiledWorkflow,
    expected_action_abi_digests: &[(ActionId, WorkflowDigest)],
) -> RuntimeResult<Option<RecoveredPendingActionTicket>> {
    let Some((entry, rest)) = seed.pending_actions.split_first() else {
        return Ok(None);
    };
    if !rest.is_empty() {
        return Err(cannot_resume_error("pending_actions"));
    }
    matching_pending_action_ticket(
        seed.summary.run,
        entry,
        events,
        workflow,
        expected_action_abi_digests,
    )
    .map(Some)
}

fn matching_pending_action_ticket(
    expected_run: RunId,
    entry: &RecoveredPendingAction,
    events: &[vb_storage::JournalEvent],
    workflow: &CompiledWorkflow,
    expected_action_abi_digests: &[(ActionId, WorkflowDigest)],
) -> RuntimeResult<RecoveredPendingActionTicket> {
    let mut recovered = None;
    for event in events {
        match pending_action_event_effect(
            expected_run,
            entry,
            event,
            workflow,
            expected_action_abi_digests,
        )? {
            PendingActionEventEffect::Scheduled(evidence) => {
                if let Some(existing) = recovered
                    && existing != evidence
                {
                    return Err(cannot_resume_error("pending_actions"));
                }
                recovered = Some(evidence);
            }
            PendingActionEventEffect::Resolved => {
                recovered = None;
            }
            PendingActionEventEffect::Irrelevant => {}
        }
    }
    recovered.ok_or_else(|| cannot_resume_error("pending_actions"))
}
