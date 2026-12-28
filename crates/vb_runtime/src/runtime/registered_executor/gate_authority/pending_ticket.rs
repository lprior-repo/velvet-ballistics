use super::grant_route::{Effect, waits_after};
use super::{ExecutorError, RegisteredExecutionError};
use vb_core::action::ActionTicket;
use vb_storage::JournalEvent;

pub(super) type PendingTicket = (ActionTicket, u64);

pub(super) fn advance_pending_ticket(
    pending: &mut Option<PendingTicket>,
    event: &JournalEvent,
    opening_seq: u64,
    action: vb_core::ActionId,
) -> Result<(), RegisteredExecutionError> {
    let (effect, scheduled) = effect_of(*pending, event, opening_seq, action);
    match waits_after(pending.is_some(), effect) {
        None => return Err(ExecutorError::Unauthorized.into()),
        Some(false) => *pending = None,
        Some(true) => *pending = scheduled.or(*pending),
    }
    Ok(())
}

/// What a row before the opening does to the waiting ticket, and the ticket
/// that it schedules.
fn effect_of(
    pending: Option<PendingTicket>,
    event: &JournalEvent,
    opening_seq: u64,
    action: vb_core::ActionId,
) -> (Effect, Option<PendingTicket>) {
    if event.seq().get() >= opening_seq {
        return (Effect::Nothing, None);
    }
    let settles = match event {
        JournalEvent::ActionScheduledTicket {
            run, seq, ticket, ..
        } if ticket.action == action && *run == ticket.run => {
            return (Effect::Schedules, Some((*ticket, seq.get())));
        }
        JournalEvent::ActionCompletedEnvelope { ticket, .. }
        | JournalEvent::ActionAbandoned { ticket, .. } => completion_matches(pending, *ticket),
        JournalEvent::ActionFailedEvent { .. } => {
            pending.is_some_and(|entry| failure_matches_pending(entry, event))
        }
        _ => false,
    };
    let effect = if settles {
        Effect::Settles
    } else {
        Effect::Nothing
    };
    (effect, None)
}

fn completion_matches(pending: Option<PendingTicket>, ticket: ActionTicket) -> bool {
    pending.is_some_and(|(current, _)| current == ticket)
}

fn failure_matches_pending(pending: PendingTicket, event: &JournalEvent) -> bool {
    let (ticket, scheduled_seq) = pending;
    match event {
        JournalEvent::ActionFailedEvent {
            run,
            seq,
            step,
            action,
            attempt,
        } => {
            *run == ticket.run
                && seq.get() > scheduled_seq
                && *step == ticket.step
                && *action == ticket.action
                && *attempt == ticket.attempt
        }
        _ => false,
    }
}
