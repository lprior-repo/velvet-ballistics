use super::{TraceEntry, TraceStatus};
use vb_core::ActionTicket;
use vb_storage::JournalEvent as Event;

pub(super) fn trace(index: usize, event: &Event) -> Option<TraceEntry> {
    let (kind, status, step, action) = match event {
        Event::ActionScheduled { step, action, .. } => {
            ("ActionScheduled", TraceStatus::Active, step, action)
        }
        Event::ActionCompletedEvent { step, action, .. } => {
            ("ActionCompleted", TraceStatus::Completed, step, action)
        }
        Event::ActionFailedEvent { step, action, .. } => {
            ("ActionFailed", TraceStatus::Failed, step, action)
        }
        _ => return ticket_trace(index, event),
    };
    Some(
        TraceEntry::new(index, event, kind, Some(status))
            .at_step(*step)
            .for_action(*action)
            .field("action", action.get()),
    )
}

fn ticket_trace(index: usize, event: &Event) -> Option<TraceEntry> {
    Some(match event {
        Event::ActionScheduledTicket {
            ticket,
            input,
            output,
            ..
        } => entry(
            index,
            event,
            "ActionScheduledTicket",
            Some(TraceStatus::Active),
            ticket,
        )
        .field("input", input.get())
        .field("output", output.get()),
        Event::PolicyDecisionEvent { decision, .. } => {
            entry(index, event, "PolicyDecision", None, &decision.ticket)
                .field("outcome", format!("{:?}", decision.outcome))
                .field("layer", format!("{:?}", decision.layer))
        }
        _ => return ticket_outcome(index, event),
    })
}

fn ticket_outcome(index: usize, event: &Event) -> Option<TraceEntry> {
    Some(match event {
        Event::ActionCompletedEnvelope {
            ticket,
            output,
            outcome,
            ..
        } => entry(
            index,
            event,
            "ActionCompletedEnvelope",
            Some(TraceStatus::Completed),
            ticket,
        )
        .field("output", output.get())
        .field("outcome", format!("{outcome:?}")),
        Event::ActionAbandoned { ticket, .. } => entry(
            index,
            event,
            "ActionAbandoned",
            Some(TraceStatus::Cancelled),
            ticket,
        ),
        _ => return None,
    })
}

fn entry(
    index: usize,
    event: &Event,
    kind: &'static str,
    status: Option<TraceStatus>,
    ticket: &ActionTicket,
) -> TraceEntry {
    TraceEntry::new(index, event, kind, status)
        .at_step(ticket.step)
        .for_action(ticket.action)
}
