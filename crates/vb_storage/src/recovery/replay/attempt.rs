#![forbid(unsafe_code)]

use super::attempt_kernel;
use crate::JournalEvent;
use vb_core::StepIdx;

/// The attempt a run is on: the largest run attempt that any row carries.
/// This is the one definition shared by cancel, startup, replay, diff and incident.
#[must_use]
pub fn run_attempt(events: &[JournalEvent]) -> u16 {
    events.iter().filter_map(run_attempt_of).fold(1, u16::max)
}

/// Keep rows that belong to the current run attempt and rows with no attempt.
/// Rows without an attempt are run lifecycle metadata and apply to every attempt.
#[must_use]
pub fn current_attempt_events(events: &[JournalEvent]) -> Vec<JournalEvent> {
    let current = run_attempt(events);
    events
        .iter()
        .filter(|event| run_attempt_of(event).is_none_or(|attempt| attempt == current))
        .cloned()
        .collect()
}

/// The run attempt a row carries, or `None` when it is not a run attempt.
/// An action's own attempt (`ActionScheduled`, `ActionCompletedEvent`, `ActionFailedEvent`)
/// and the next-attempt number on `RetryCheckpoint` are not run attempts.
fn run_attempt_of(event: &JournalEvent) -> Option<u16> {
    match event {
        JournalEvent::ActionScheduled { .. }
        | JournalEvent::ActionCompletedEvent { .. }
        | JournalEvent::ActionFailedEvent { .. }
        | JournalEvent::RetryCheckpoint { .. } => None,
        JournalEvent::ActionScheduledTicket { ticket, .. }
        | JournalEvent::ActionCompletedEnvelope { ticket, .. }
        | JournalEvent::ActionAbandoned { ticket, .. } => Some(ticket.run_attempt),
        _ => event.attempt(),
    }
}

#[must_use]
pub const fn replay_attempt_or_default(attempt: Option<u16>) -> u16 {
    attempt_kernel::or_first(attempt)
}

#[must_use]
pub const fn replay_attempt_is_current(attempt: Option<u16>, max_attempt: u16) -> bool {
    !attempt_kernel::is_stale(attempt, max_attempt)
}

#[must_use]
pub const fn replay_attempt_is_stale(attempt: Option<u16>, max_attempt: u16) -> bool {
    attempt_kernel::is_stale(attempt, max_attempt)
}

#[must_use]
pub const fn replay_step_order_diverges(previous: Option<StepIdx>, current: StepIdx) -> bool {
    let previous = match previous {
        Some(step) => Some(step.get()),
        None => None,
    };
    attempt_kernel::steps_back(previous, current.get())
}
