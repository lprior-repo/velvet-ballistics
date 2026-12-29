use super::{TraceEntry, TraceStatus};
use vb_storage::JournalEvent as Event;

pub(super) fn trace(index: usize, event: &Event) -> Option<TraceEntry> {
    let entry = |kind, status| TraceEntry::new(index, event, kind, Some(status));
    Some(match event {
        Event::StepStarted { step, .. } => entry("StepStarted", TraceStatus::Active).at_step(*step),
        Event::StepSucceeded { step, output, .. } => entry("StepSucceeded", TraceStatus::Completed)
            .at_step(*step)
            .field("output", output.get()),
        Event::SlotWrittenEvent { slot, .. } => {
            entry("SlotWritten", TraceStatus::Completed).field("slot", slot.get())
        }
        Event::StepFailed { step, attempt, .. } => entry("StepFailed", TraceStatus::Failed)
            .at_step(*step)
            .field("attempt", *attempt),
        Event::RetryCheckpoint { step, attempt, .. } => {
            entry("RetryCheckpoint", TraceStatus::Active)
                .at_step(*step)
                .field("attempt", *attempt)
        }
        _ => return suspension(index, event),
    })
}

fn suspension(index: usize, event: &Event) -> Option<TraceEntry> {
    let entry = |kind, status| TraceEntry::new(index, event, kind, Some(status));
    Some(match event {
        Event::WaitScheduledEvent { step, .. } => {
            entry("WaitScheduled", TraceStatus::Active).at_step(*step)
        }
        Event::AskScheduledEvent { step, .. } => {
            entry("AskScheduled", TraceStatus::WaitingAnswer).at_step(*step)
        }
        Event::AskAnsweredEvent { step, .. } => {
            entry("AskAnswered", TraceStatus::Completed).at_step(*step)
        }
        Event::RetryScheduledEvent { step, .. } => {
            entry("RetryScheduled", TraceStatus::Active).at_step(*step)
        }
        Event::SuspensionDeadlineEvent {
            step,
            deadline_unix_ms,
            ..
        } => entry("SuspensionDeadline", TraceStatus::Active)
            .at_step(*step)
            .field("deadline_unix_ms", *deadline_unix_ms),
        _ => return resolution(index, event),
    })
}

fn resolution(index: usize, event: &Event) -> Option<TraceEntry> {
    let entry = |kind, step| {
        TraceEntry::new(index, event, kind, Some(TraceStatus::Completed)).at_step(step)
    };
    Some(match event {
        Event::WaitResolvedEvent { step, attempt, .. } => {
            entry("WaitResolved", *step).field("attempt", *attempt)
        }
        Event::AskTimedOutEvent { step, attempt, .. } => {
            entry("AskTimedOut", *step).field("attempt", *attempt)
        }
        _ => return None,
    })
}
