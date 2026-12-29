use super::{TraceEntry, TraceStatus};
use vb_storage::JournalEvent as Event;

pub(super) fn trace(index: usize, event: &Event) -> Option<TraceEntry> {
    lifecycle(index, event)
        .or_else(|| admission(index, event))
        .or_else(|| answers(index, event))
}

fn lifecycle(index: usize, event: &Event) -> Option<TraceEntry> {
    let entry = |kind, status| TraceEntry::new(index, event, kind, Some(status));
    Some(match event {
        Event::RunCancelled { .. } => entry("RunCancelled", TraceStatus::Cancelled),
        Event::RunKilled { .. } => entry("RunKilled", TraceStatus::Cancelled),
        Event::RunFinished { result, .. } => {
            entry("RunFinished", TraceStatus::Completed).field("result", result.get())
        }
        Event::RunFailedEvent { .. } => entry("RunFailed", TraceStatus::Failed),
        Event::RunResumed { run, .. } => {
            entry("RunResumed", TraceStatus::Active).field("run", run.get())
        }
        Event::RunRetried { run, .. } => {
            entry("RunRetried", TraceStatus::Active).field("run", run.get())
        }
        _ => return None,
    })
}

fn admission(index: usize, event: &Event) -> Option<TraceEntry> {
    let pending = |kind| TraceEntry::new(index, event, kind, Some(TraceStatus::Pending));
    Some(match event {
        Event::RunAccepted { run, workflow, .. } => pending("RunAccepted")
            .field("run", run.get())
            .field("workflow", format!("{workflow:?}")),
        Event::RunAdmission {
            artifact_digest,
            granted_capabilities,
            policy,
            ..
        } => pending("RunAdmission")
            .field("artifact_digest", format!("{artifact_digest:?}"))
            .field("granted_capabilities", format!("{granted_capabilities:?}"))
            .field("policy", format!("{policy:?}")),
        Event::CompatibilityDecisionEvent { run, decision, .. } => {
            TraceEntry::new(index, event, "CompatibilityDecision", None)
                .field("run", run.get())
                .field("boundary", format!("{:?}", decision.boundary))
                .field("class", format!("{:?}", decision.class))
                .field("rule", format!("{:?}", decision.rule))
                .field("decision_code", format!("{:?}", decision.decision_code))
        }
        _ => return None,
    })
}

fn answers(index: usize, event: &Event) -> Option<TraceEntry> {
    Some(match event {
        Event::RunAnswered {
            run,
            slot_idx,
            answer,
            ..
        } => TraceEntry::new(index, event, "RunAnswered", Some(TraceStatus::Completed))
            .field("run", run.get())
            .field("slot_idx", slot_idx.get())
            .field("answer", format!("{answer:?}")),
        Event::RunContinuation { carrier } => {
            let header = carrier.header();
            TraceEntry::new(index, event, "RunContinuation", Some(TraceStatus::Active))
                .field("run", header.run().get())
                .field("attempt", header.actual_attempt())
                .field("prior_seq", header.prior_seq().get())
        }
        _ => return None,
    })
}
