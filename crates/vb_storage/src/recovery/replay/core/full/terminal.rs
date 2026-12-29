use crate::JournalEvent;
use crate::recovery::replay::attempt::run_attempt;

mod ending;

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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::EventSeq;
    use vb_core::{RunId, SlotIdx, StepIdx};

    #[test]
    fn terminal_selection_uses_latest_matching_row_not_latest_ending() {
        let run = RunId::new(47);
        let end = |seq, attempt| JournalEvent::RunFinished {
            run,
            seq: EventSeq::new(seq),
            result: SlotIdx::ZERO,
            attempt,
        };
        let start = JournalEvent::StepStarted {
            run,
            seq: EventSeq::new(1),
            step: StepIdx::ZERO,
            attempt: 2,
        };
        let rows = [end(0, 1), start, end(2, 2), end(3, 2), end(4, 1)];
        assert_eq!(extract_terminal(&[]), None);
        assert_eq!(extract_terminal(&rows[..2]), None);
        assert_eq!(extract_terminal(&rows), Some(&rows[3]));
    }
}
