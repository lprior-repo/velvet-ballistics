//! Reference replay model.
//!
//! This is the canonical reference implementation for journal replay.
//! Use this to verify replay correctness.

mod model;

pub use model::{ReplayError, ReplayModel, ReplayPhase, ReplayState};

#[cfg(test)]
mod tests {
    use super::*;
    use vb_core::{RunId, StepIdx, WorkflowDigest};
    use vb_storage::{EventSeq, JournalEvent};

    fn accepted_event(run: u64) -> JournalEvent {
        JournalEvent::RunAccepted {
            run: RunId::new(run),
            seq: EventSeq::new(0),
            workflow: WorkflowDigest::from_bytes([0; 32]),
        }
    }

    #[test]
    fn replay_cursor_preserves_order_and_remains_exhausted() {
        let events = vec![accepted_event(1), accepted_event(2)];
        for _ in 0..2 {
            let mut state = ReplayState::new(events.clone());
            for expected in &events {
                assert_eq!(state.replay_next(), Some(expected.clone()));
            }
            for _ in 0..3 {
                assert_eq!(state.replay_next(), None);
                assert_eq!(state.last_applied_event_index, events.len());
                assert!(state.is_replay_complete());
                assert_eq!(state.events, events);
                assert_eq!(state.phase, ReplayPhase::Replay);
            }
            state.transition_to_live();
            assert_eq!(state.replay_next(), None);
            assert_eq!(state.last_applied_event_index, events.len());
            assert_eq!(state.phase, ReplayPhase::Live);
        }
    }

    #[test]
    fn replay_empty_and_out_of_bounds_cursors_leave_state_unchanged() {
        for events in [Vec::new(), vec![accepted_event(1)]] {
            for index in [events.len(), events.len().saturating_add(1), usize::MAX] {
                let mut state = ReplayState::new(events.clone());
                state.last_applied_event_index = index;
                for _ in 0..2 {
                    assert_eq!(state.replay_next(), None);
                    assert_eq!(state.last_applied_event_index, index);
                    assert_eq!(state.events, events);
                    assert_eq!(state.phase, ReplayPhase::Replay);
                    assert!(state.is_replay_complete());
                }
            }
        }
        let events = vec![accepted_event(1), accepted_event(2)];
        let mut resumed = ReplayState::new(events.clone());
        resumed.last_applied_event_index = 1;
        assert_eq!(resumed.replay_next(), Some(accepted_event(2)));
        assert_eq!(resumed.replay_next(), None);
        assert_eq!(resumed.last_applied_event_index, events.len());
        assert_eq!(resumed.events, events);
    }

    #[test]
    fn snapshot_tail_requires_exact_length_order_and_prefix() {
        let empty: &[JournalEvent] = &[];
        let first = [accepted_event(1)];
        let second = [accepted_event(2)];
        let full = [accepted_event(1), accepted_event(2)];
        let cases = [
            (empty, empty, empty, true),
            (empty, full.as_slice(), full.as_slice(), true),
            (first.as_slice(), second.as_slice(), full.as_slice(), true),
            (full.as_slice(), empty, full.as_slice(), true),
            (second.as_slice(), second.as_slice(), full.as_slice(), false),
            (first.as_slice(), first.as_slice(), full.as_slice(), false),
            (full.as_slice(), second.as_slice(), full.as_slice(), false),
            (full.as_slice(), empty, first.as_slice(), false),
            (first.as_slice(), empty, full.as_slice(), false),
            (empty, first.as_slice(), full.as_slice(), false),
            (first.as_slice(), second.as_slice(), empty, false),
        ];
        for (prefix, tail, journal, expected) in cases {
            assert_eq!(
                ReplayModel::snapshot_plus_tail_equals_full(prefix, tail, journal),
                expected
            );
        }
    }

    #[test]
    fn test_replay_state_transitions() {
        let events = vec![JournalEvent::RunAccepted {
            run: RunId::new(1),
            seq: EventSeq::new(0),
            workflow: WorkflowDigest::from_bytes([0; 32]),
        }];

        let mut state = ReplayState::new(events);
        assert_eq!(state.phase, ReplayPhase::Replay);
        assert!(!state.is_replay_complete());

        state.replay_next();
        assert!(state.is_replay_complete());

        state.transition_to_live();
        assert_eq!(state.phase, ReplayPhase::Live);
    }

    fn scheduled_event(run: u64, seq: u64, step: u16, attempt: u16) -> JournalEvent {
        JournalEvent::ActionScheduled {
            run: RunId::new(run),
            seq: EventSeq::new(seq),
            step: StepIdx::new(step),
            action: vb_core::ActionId::new(0),
            attempt,
        }
    }

    fn completed_event(run: u64, seq: u64, step: u16, attempt: u16) -> JournalEvent {
        JournalEvent::ActionCompletedEvent {
            run: RunId::new(run),
            seq: EventSeq::new(seq),
            step: StepIdx::new(step),
            action: vb_core::ActionId::new(0),
            attempt,
        }
    }

    #[test]
    fn stale_completion_rejected_when_older_attempt_completes_after_newer() {
        let events = vec![
            scheduled_event(1, 0, 0, 1),
            scheduled_event(1, 1, 0, 2),
            completed_event(1, 2, 0, 1),
            completed_event(1, 3, 0, 2),
            completed_event(1, 4, 1, 1),
            completed_event(2, 5, 0, 1),
        ];
        let errors = ReplayModel::check_stale_completion_rejected(&events, RunId::new(1));
        assert_eq!(
            errors,
            vec![ReplayError::StaleCompletion { event_index: 2 }]
        );
    }

    #[test]
    fn monotonic_attempts_and_distinct_steps_are_not_stale() {
        let events = vec![
            scheduled_event(1, 0, 0, 1),
            completed_event(1, 1, 0, 1),
            scheduled_event(1, 2, 0, 2),
            completed_event(1, 3, 0, 2),
            scheduled_event(1, 4, 1, 1),
            completed_event(1, 5, 1, 1),
        ];
        let errors = ReplayModel::check_stale_completion_rejected(&events, RunId::new(1));
        assert!(errors.is_empty());
    }

    #[test]
    fn validate_dispatch_and_duplicate_non_idempotent_detect_violations() {
        let events = vec![
            scheduled_event(2, 0, 0, 1),
            completed_event(1, 1, 0, 1),
            completed_event(1, 2, 0, 1),
        ];
        assert_eq!(
            ReplayModel::validate_journal_before_dispatch(&events, RunId::new(1)),
            vec![ReplayError::WrongRun {
                expected: RunId::new(1),
                got: RunId::new(2),
            }]
        );
        assert_eq!(
            ReplayModel::check_no_duplicate_non_idempotent(&events),
            vec![ReplayError::DuplicateNonIdempotentEffect {
                run: RunId::new(1),
                step: StepIdx::new(0),
                attempt: 1,
            }]
        );
    }
}
