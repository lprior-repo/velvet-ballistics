use super::{TraceEntry, TraceStatus};
use vb_core::manual_gate::{GateOutcome, GateOutcomeRecord};
use vb_storage::JournalEvent as Event;

fn status(outcome: GateOutcome) -> TraceStatus {
    match outcome {
        GateOutcome::Approved | GateOutcome::BreakGlassApproved => TraceStatus::Completed,
        GateOutcome::Denied => TraceStatus::Failed,
        GateOutcome::MoreEvidenceRequested | GateOutcome::Escalated => TraceStatus::WaitingAnswer,
        GateOutcome::Delegated => TraceStatus::Active,
    }
}

pub(super) fn trace(index: usize, event: &Event) -> Option<TraceEntry> {
    let (kind, record): (_, &GateOutcomeRecord) = match event {
        Event::GateDecisionEvent { record, .. } => ("GateDecision", record),
        Event::GateDecisionBoundEvent { record, .. } => ("GateDecisionBound", &record.record),
        _ => return opened(index, event),
    };
    Some(
        TraceEntry::new(index, event, kind, Some(status(record.outcome)))
            .for_action(record.action)
            .field("run", event.run_id().get())
            .field("gate", record.gate.get())
            .field("decision", format!("{:?}", record.decision))
            .field("outcome", format!("{:?}", record.outcome)),
    )
}

fn opened(index: usize, event: &Event) -> Option<TraceEntry> {
    let (kind, gate, opened_at_ms, requester) = match event {
        Event::GateOpenedEvent {
            gate,
            opened_at_ms,
            requester,
            ..
        } => ("GateOpened", gate, opened_at_ms, requester),
        Event::GateOpenedBoundEvent {
            gate,
            opened_at_ms,
            requester,
            ..
        } => ("GateOpenedBound", &gate.gate, opened_at_ms, requester),
        _ => return None,
    };
    Some(
        TraceEntry::new(index, event, kind, Some(TraceStatus::WaitingAnswer))
            .for_action(gate.action)
            .field("run", event.run_id().get())
            .field("gate", gate.id.get())
            .field("opened_at_ms", *opened_at_ms)
            .field("requester", requester.value()),
    )
}
