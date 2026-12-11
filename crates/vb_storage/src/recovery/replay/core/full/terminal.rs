use crate::JournalEvent;
use crate::recovery::replay::attempt::compute_max_attempt;

/// Checks whether a run has reached a terminal state.
///
/// The set of terminal variants matches every variant of
/// [`crate::recovery::types::RecoveryTerminalState`]; an inconsistency here
/// causes `extract_terminal` to drop `RunKilled` events, `has_terminal_event`
/// to misclassify killed runs as in-progress for retention-policy purposes,
/// and `recover_all_incomplete_runs` to incorrectly include them.
#[must_use]
pub fn is_terminal_event(event: &JournalEvent) -> bool {
    matches!(
        event,
        JournalEvent::RunFinished { .. }
            | JournalEvent::RunCancelled { .. }
            | JournalEvent::RunKilled { .. }
            | JournalEvent::RunFailedEvent { .. }
    )
}

/// Extracts the terminal event from a replay sequence, if any.
///
/// Only considers terminal events from the latest execution attempt.
/// Terminal events from older (stale) attempts are ignored.
pub fn extract_terminal(events: &[JournalEvent]) -> Option<&JournalEvent> {
    let max_attempt = compute_max_attempt(events);
    events
        .iter()
        .rev()
        .find(|event| is_terminal_event(event) && event.attempt().unwrap_or(1) == max_attempt)
}
