const CALLS: [&str; 1] = ["ending::eligible"];

#[path = "crates/vb_storage/src/recovery/replay/core/full/terminal.rs"]
mod terminal {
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

pub fn extract_terminal(events: &[JournalEvent]) -> Option<&JournalEvent> {
    let max_attempt = run_attempt(events);
    events
        .iter()
        .rev()
        .find(|event| ending::eligible(is_terminal_event(event), event.attempt(), max_attempt))
}

}
