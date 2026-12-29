mod pending_effect;

use vb_core::CompiledWorkflow;
use vb_core::action::ActionTicket;
use vb_core::ids::{ActionId, RunId, SlotIdx, WorkflowDigest};
use vb_storage::recovery::RecoveredPendingAction;

use super::super::RecoveredPendingActionTicket;
use crate::RuntimeResult;

use super::validate::validate_pending_action_ticket_event;

pub(super) enum PendingActionEventEffect {
    Scheduled(RecoveredPendingActionTicket),
    Resolved,
    Irrelevant,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct PendingActionTicketEvent {
    pub(super) run: RunId,
    pub(super) ticket: ActionTicket,
    pub(super) input: SlotIdx,
    pub(super) output: SlotIdx,
    pub(super) action_abi_digest: WorkflowDigest,
}

pub(super) fn pending_action_event_effect(
    expected_run: RunId,
    entry: &RecoveredPendingAction,
    event: &vb_storage::JournalEvent,
    workflow: &CompiledWorkflow,
    expected_action_abi_digests: &[(ActionId, WorkflowDigest)],
) -> RuntimeResult<PendingActionEventEffect> {
    if let Some(effect) = scheduled_pending_action_effect(
        expected_run,
        entry,
        event,
        workflow,
        expected_action_abi_digests,
    )? {
        return Ok(effect);
    }
    Ok(resolved_pending_action_effect(expected_run, entry, event))
}

fn scheduled_pending_action_effect(
    expected_run: RunId,
    entry: &RecoveredPendingAction,
    event: &vb_storage::JournalEvent,
    workflow: &CompiledWorkflow,
    expected_action_abi_digests: &[(ActionId, WorkflowDigest)],
) -> RuntimeResult<Option<PendingActionEventEffect>> {
    let Some((seq, ticket_event)) = scheduled_ticket_event_for_entry(entry, event) else {
        return Ok(None);
    };
    validate_pending_action_ticket_event(
        expected_run,
        entry,
        ticket_event,
        workflow,
        expected_action_abi_digests,
    )?;
    Ok(Some(scheduled_ticket_effect(seq, ticket_event)))
}

fn scheduled_ticket_event_for_entry(
    entry: &RecoveredPendingAction,
    event: &vb_storage::JournalEvent,
) -> Option<(vb_storage::EventSeq, PendingActionTicketEvent)> {
    let (seq, ticket_event) = scheduled_ticket_record(event)?;
    pending_effect::same_action(
        entry.step.get(),
        entry.action.get(),
        ticket_event.ticket.step.get(),
        ticket_event.ticket.action.get(),
    )
    .then_some((seq, ticket_event))
}

fn scheduled_ticket_record(
    event: &vb_storage::JournalEvent,
) -> Option<(vb_storage::EventSeq, PendingActionTicketEvent)> {
    let vb_storage::JournalEvent::ActionScheduledTicket {
        run,
        seq,
        ticket,
        input,
        output,
        action_abi_digest,
    } = event
    else {
        return None;
    };
    Some((
        *seq,
        PendingActionTicketEvent {
            run: *run,
            ticket: *ticket,
            input: *input,
            output: *output,
            action_abi_digest: *action_abi_digest,
        },
    ))
}

fn scheduled_ticket_effect(
    seq: vb_storage::EventSeq,
    event: PendingActionTicketEvent,
) -> PendingActionEventEffect {
    PendingActionEventEffect::Scheduled(RecoveredPendingActionTicket::new(
        seq,
        event.ticket,
        event.input,
        event.output,
        event.action_abi_digest,
    ))
}

fn resolved_pending_action_effect(
    expected_run: RunId,
    entry: &RecoveredPendingAction,
    event: &vb_storage::JournalEvent,
) -> PendingActionEventEffect {
    let (step, action) = match event {
        vb_storage::JournalEvent::ActionCompletedEvent { action, step, .. }
        | vb_storage::JournalEvent::ActionFailedEvent { action, step, .. } => (*step, *action),
        vb_storage::JournalEvent::ActionCompletedEnvelope { ticket, .. }
        | vb_storage::JournalEvent::ActionAbandoned { ticket, .. } => (ticket.step, ticket.action),
        _ => return PendingActionEventEffect::Irrelevant,
    };
    if pending_effect::resolves(
        expected_run.get(),
        entry.step.get(),
        entry.action.get(),
        event.run_id().get(),
        step.get(),
        action.get(),
    ) {
        PendingActionEventEffect::Resolved
    } else {
        PendingActionEventEffect::Irrelevant
    }
}

#[cfg(test)]
mod effect_tests;
