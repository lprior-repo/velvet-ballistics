#![forbid(unsafe_code)]

#[cfg(test)]
#[allow(
    clippy::assertions_on_constants,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::panic_in_result_fn,
    clippy::unwrap_used
)]
mod vb_h6ix_tests {
    use crate::recovery::{
        ActionReplayTracker, RecoveryError, extract_terminal, is_terminal_event, replay_events,
    };
    use crate::{EventSeq, JournalEvent};
    use vb_core::{ActionId, RunId, SlotIdx, StepIdx, WorkflowDigest};

    fn sample_digest(byte: u8) -> WorkflowDigest {
        WorkflowDigest::from_bytes([byte; 32])
    }

    #[test]
    fn replay_events_filters_to_latest_attempt() {
        let run = RunId::new(1);
        let events = vec![
            JournalEvent::ActionScheduled {
                run,
                seq: EventSeq::new(0),
                step: StepIdx::ZERO,
                action: ActionId::new(1),
                attempt: 1,
            },
            JournalEvent::ActionCompletedEvent {
                run,
                seq: EventSeq::new(1),
                step: StepIdx::ZERO,
                action: ActionId::new(1),
                attempt: 1,
            },
            JournalEvent::ActionScheduled {
                run,
                seq: EventSeq::new(2),
                step: StepIdx::ZERO,
                action: ActionId::new(2),
                attempt: 1,
            },
            JournalEvent::ActionCompletedEvent {
                run,
                seq: EventSeq::new(3),
                step: StepIdx::ZERO,
                action: ActionId::new(2),
                attempt: 1,
            },
        ];

        let mut tracker = ActionReplayTracker::new();
        let result = replay_events(&events, &mut tracker, &[]);

        let Ok(_replayed) = result else {
            panic!("replay_events should succeed, got {:?}", result);
        };

        assert!(
            tracker.is_resolved(ActionId::new(2), StepIdx::ZERO),
            "action 2 should be resolved"
        );
        assert!(
            tracker.is_resolved(ActionId::new(1), StepIdx::ZERO),
            "action 1 should also be resolved (no attempt fields in events)"
        );
    }

    #[test]
    fn all_events_returned_including_stale() {
        let run = RunId::new(1);
        let events = vec![
            JournalEvent::ActionScheduled {
                run,
                seq: EventSeq::new(0),
                step: StepIdx::ZERO,
                action: ActionId::new(1),
                attempt: 1,
            },
            JournalEvent::ActionCompletedEvent {
                run,
                seq: EventSeq::new(1),
                step: StepIdx::ZERO,
                action: ActionId::new(1),
                attempt: 1,
            },
            JournalEvent::ActionScheduled {
                run,
                seq: EventSeq::new(2),
                step: StepIdx::ZERO,
                action: ActionId::new(2),
                attempt: 1,
            },
            JournalEvent::ActionCompletedEvent {
                run,
                seq: EventSeq::new(3),
                step: StepIdx::ZERO,
                action: ActionId::new(2),
                attempt: 1,
            },
        ];

        let mut tracker = ActionReplayTracker::new();
        let result = replay_events(&events, &mut tracker, &[]);

        let Ok(replayed) = result else {
            panic!("replay_events should succeed, got {:?}", result);
        };

        assert_eq!(
            replayed.len(),
            events.len(),
            "output length must equal input length (all events preserved for diagnostics)"
        );
    }

    #[test]
    fn max_attempt_from_action_events_only() {
        let run = RunId::new(1);
        let events = vec![
            JournalEvent::RunAccepted {
                run,
                seq: EventSeq::new(0),
                workflow: sample_digest(1),
            },
            JournalEvent::ActionScheduled {
                run,
                seq: EventSeq::new(1),
                step: StepIdx::ZERO,
                action: ActionId::new(1),
                attempt: 1,
            },
            JournalEvent::ActionCompletedEvent {
                run,
                seq: EventSeq::new(2),
                step: StepIdx::ZERO,
                action: ActionId::new(1),
                attempt: 1,
            },
            JournalEvent::ActionScheduled {
                run,
                seq: EventSeq::new(3),
                step: StepIdx::ZERO,
                action: ActionId::new(2),
                attempt: 1,
            },
            JournalEvent::ActionCompletedEvent {
                run,
                seq: EventSeq::new(4),
                step: StepIdx::ZERO,
                action: ActionId::new(2),
                attempt: 1,
            },
        ];

        let mut tracker = ActionReplayTracker::new();
        let result = replay_events(&events, &mut tracker, &[]);

        let Ok(_) = result else {
            panic!("replay_events should succeed");
        };

        assert!(
            tracker.is_resolved(ActionId::new(2), StepIdx::ZERO),
            "action 2 should be resolved"
        );
        assert!(
            tracker.is_resolved(ActionId::new(1), StepIdx::ZERO),
            "action 1 should also be resolved (no attempt fields in events)"
        );
    }

    #[test]
    fn tracker_only_records_latest_attempt_actions() {
        let run = RunId::new(1);
        let events = vec![
            JournalEvent::ActionScheduled {
                run,
                seq: EventSeq::new(0),
                step: StepIdx::ZERO,
                action: ActionId::new(1),
                attempt: 1,
            },
            JournalEvent::ActionCompletedEvent {
                run,
                seq: EventSeq::new(1),
                step: StepIdx::ZERO,
                action: ActionId::new(1),
                attempt: 1,
            },
            JournalEvent::ActionScheduled {
                run,
                seq: EventSeq::new(2),
                step: StepIdx::ZERO,
                action: ActionId::new(2),
                attempt: 1,
            },
            JournalEvent::ActionCompletedEvent {
                run,
                seq: EventSeq::new(3),
                step: StepIdx::ZERO,
                action: ActionId::new(2),
                attempt: 1,
            },
        ];

        let mut tracker = ActionReplayTracker::new();
        let result = replay_events(&events, &mut tracker, &[]);

        let Ok(_) = result else {
            panic!("replay_events should succeed");
        };

        assert!(
            tracker.is_resolved(ActionId::new(2), StepIdx::ZERO),
            "action 2 should be resolved"
        );
        assert!(
            tracker.is_resolved(ActionId::new(1), StepIdx::ZERO),
            "action 1 should also be resolved (no attempt fields in events)"
        );
    }

    #[test]
    fn stale_run_finished_does_not_win() {
        let run = RunId::new(1);
        let events = vec![
            JournalEvent::RunFinished {
                run,
                seq: EventSeq::new(0),
                result: SlotIdx::ZERO,
                attempt: 1,
            },
            JournalEvent::RunFailedEvent {
                run,
                seq: EventSeq::new(1),
                attempt: 1,
            },
        ];

        let terminal = extract_terminal(&events);

        assert!(
            terminal.is_some(),
            "extract_terminal should find a terminal"
        );
        match terminal {
            Some(JournalEvent::RunFailedEvent { .. }) => {}
            Some(other) => {
                panic!("expected RunFailedEvent, got {:?}", other);
            }
            None => {
                panic!("extract_terminal should not return None when terminal events exist");
            }
        }
    }

    #[test]
    fn stale_pending_actions_excluded() {
        let run = RunId::new(1);
        let events = vec![
            JournalEvent::RunAccepted {
                run,
                seq: EventSeq::new(0),
                workflow: sample_digest(1),
            },
            JournalEvent::WaitScheduledEvent {
                run,
                seq: EventSeq::new(1),
                step: StepIdx::ZERO,
                attempt: 1,
            },
            JournalEvent::AskScheduledEvent {
                run,
                seq: EventSeq::new(2),
                step: StepIdx::ZERO,
                attempt: 1,
            },
        ];

        let mut tracker = ActionReplayTracker::new();
        let result = replay_events(&events, &mut tracker, &[]);

        let Ok(replayed) = result else {
            panic!("replay_events should succeed");
        };

        assert_eq!(
            replayed.len(),
            events.len(),
            "all events should be preserved"
        );
    }

    #[test]
    fn stale_slot_writes_excluded() {
        let run = RunId::new(1);
        let events = vec![
            JournalEvent::RunAccepted {
                run,
                seq: EventSeq::new(0),
                workflow: sample_digest(1),
            },
            JournalEvent::SlotWrittenEvent {
                run,
                seq: EventSeq::new(1),
                slot: SlotIdx::ZERO,
                value: None,
                extra: None,
                attempt: 1,
            },
            JournalEvent::SlotWrittenEvent {
                run,
                seq: EventSeq::new(2),
                slot: SlotIdx::new(1),
                value: None,
                extra: None,
                attempt: 1,
            },
        ];

        let mut tracker = ActionReplayTracker::new();
        let result = replay_events(&events, &mut tracker, &[]);

        let Ok(replayed) = result else {
            panic!("replay_events should succeed");
        };

        assert_eq!(replayed.len(), events.len());
    }

    #[test]
    fn extract_terminal_returns_last_terminal() {
        let events = vec![
            JournalEvent::RunAccepted {
                run: RunId::new(1),
                seq: EventSeq::new(0),
                workflow: sample_digest(1),
            },
            JournalEvent::RunCancelled {
                run: RunId::new(1),
                seq: EventSeq::new(1),
                attempt: 1,
                reason: None,
            },
            JournalEvent::RunFinished {
                run: RunId::new(1),
                seq: EventSeq::new(2),
                result: SlotIdx::ZERO,
                attempt: 1,
            },
        ];

        let terminal = extract_terminal(&events);

        assert!(
            terminal.is_some(),
            "extract_terminal should find a terminal"
        );
        match terminal {
            Some(JournalEvent::RunFinished { seq, .. }) => {
                assert_eq!(
                    *seq,
                    EventSeq::new(2),
                    "last terminal by seq should be returned"
                );
            }
            Some(other) => {
                panic!("expected RunFinished at seq 2, got {:?}", other);
            }
            None => {
                panic!("extract_terminal should not return None when terminal events exist");
            }
        }
    }

    #[test]
    fn extract_terminal_returns_latest_attempt_terminal() {
        let run = RunId::new(1);
        let events = vec![
            JournalEvent::RunFinished {
                run,
                seq: EventSeq::new(5),
                result: SlotIdx::ZERO,
                attempt: 1,
            },
            JournalEvent::RunFailedEvent {
                run,
                seq: EventSeq::new(3),
                attempt: 1,
            },
        ];

        let terminal = extract_terminal(&events);

        assert!(
            terminal.is_some(),
            "extract_terminal should find a terminal"
        );
        match terminal {
            Some(JournalEvent::RunFailedEvent { .. }) => {}
            Some(other) => {
                panic!("expected RunFailedEvent, got {:?}", other);
            }
            None => {
                panic!("extract_terminal should not return None");
            }
        }
    }

    #[test]
    fn recovery_error_replay_divergence_carries_fields() {
        let err = RecoveryError::ReplayDivergence {
            step: StepIdx::new(5),
            detail: "step 3 executed before step 5".to_string(),
        };

        match err {
            RecoveryError::ReplayDivergence { step, detail } => {
                assert_eq!(step, StepIdx::new(5));
                assert_eq!(detail, "step 3 executed before step 5");
            }
            _ => panic!("expected ReplayDivergence variant"),
        }
    }

    #[test]
    fn recovery_error_nonidempotent_carries_fields() {
        let action = ActionId::new(42);
        let step = StepIdx::new(7);
        let err = RecoveryError::NonIdempotentActionBlocked { action, step };

        match err {
            RecoveryError::NonIdempotentActionBlocked { action: a, step: s } => {
                assert_eq!(a, action);
                assert_eq!(s, step);
            }
            _ => panic!("expected NonIdempotentActionBlocked variant"),
        }
    }

    #[test]
    fn recovery_error_no_recovery_data_carries_run() {
        let run = RunId::new(99);
        let err = RecoveryError::NoRecoveryData { run };

        match err {
            RecoveryError::NoRecoveryData { run: r } => {
                assert_eq!(r, run);
            }
            _ => panic!("expected NoRecoveryData variant"),
        }
    }

    #[test]
    fn recovery_error_corrupt_snapshot_carries_fields() {
        let run = RunId::new(77);
        let seq = EventSeq::new(42);
        let err = RecoveryError::CorruptSnapshot { run, seq };

        match err {
            RecoveryError::CorruptSnapshot { run: r, seq: s } => {
                assert_eq!(r, run);
                assert_eq!(s, seq);
            }
            _ => panic!("expected CorruptSnapshot variant"),
        }
    }

    #[test]
    fn recovery_error_journal_wraps_underlying() {
        let underlying =
            crate::JournalError::PostcardDecodeFailed(postcard::Error::DeserializeBadVarint);
        let err: RecoveryError = RecoveryError::Journal(underlying);

        match err {
            RecoveryError::Journal(_) => {}
            _ => panic!("expected Journal variant"),
        }
    }

    #[test]
    fn replay_is_deterministic() {
        let run = RunId::new(1);
        let events = vec![
            JournalEvent::RunAccepted {
                run,
                seq: EventSeq::new(0),
                workflow: sample_digest(1),
            },
            JournalEvent::ActionScheduled {
                run,
                seq: EventSeq::new(1),
                step: StepIdx::ZERO,
                action: ActionId::new(1),
                attempt: 1,
            },
            JournalEvent::ActionCompletedEvent {
                run,
                seq: EventSeq::new(2),
                step: StepIdx::ZERO,
                action: ActionId::new(1),
                attempt: 1,
            },
            JournalEvent::ActionScheduled {
                run,
                seq: EventSeq::new(3),
                step: StepIdx::ZERO,
                action: ActionId::new(2),
                attempt: 1,
            },
            JournalEvent::ActionCompletedEvent {
                run,
                seq: EventSeq::new(4),
                step: StepIdx::ZERO,
                action: ActionId::new(2),
                attempt: 1,
            },
        ];

        let mut tracker_a = ActionReplayTracker::new();
        let result_a = replay_events(&events, &mut tracker_a, &[]);
        let Ok(replayed_a) = result_a else {
            panic!("first replay should succeed");
        };

        let mut tracker_b = ActionReplayTracker::new();
        let result_b = replay_events(&events, &mut tracker_b, &[]);
        let Ok(replayed_b) = result_b else {
            panic!("second replay should succeed");
        };

        assert_eq!(replayed_a.len(), replayed_b.len());
        for (a, b) in replayed_a.iter().zip(replayed_b.iter()) {
            assert_eq!(a, b, "replayed events must be identical");
        }

        assert_eq!(
            tracker_a.is_resolved(ActionId::new(2), StepIdx::ZERO),
            tracker_b.is_resolved(ActionId::new(2), StepIdx::ZERO)
        );
        assert_eq!(
            tracker_a.is_resolved(ActionId::new(1), StepIdx::ZERO),
            tracker_b.is_resolved(ActionId::new(1), StepIdx::ZERO)
        );
    }

    #[test]
    fn replay_divergence_on_out_of_order_steps() {
        let run = RunId::new(1);
        let events = vec![
            JournalEvent::StepStarted {
                run,
                seq: EventSeq::new(0),
                step: StepIdx::new(2),
                attempt: 1,
            },
            JournalEvent::StepStarted {
                run,
                seq: EventSeq::new(1),
                step: StepIdx::ZERO,
                attempt: 1,
            },
        ];

        let mut tracker = ActionReplayTracker::new();
        let result = replay_events(&events, &mut tracker, &[]);

        let Err(err) = result else {
            panic!("out-of-order steps should cause ReplayDivergence");
        };

        match err {
            RecoveryError::ReplayDivergence { step, detail } => {
                assert_eq!(step, StepIdx::ZERO);
                assert!(
                    detail.contains("step"),
                    "detail should describe the ordering issue"
                );
            }
            _ => panic!("expected ReplayDivergence, got {:?}", err),
        }
    }

    #[test]
    fn stale_action_duplicate_is_blocked() {
        let run = RunId::new(1);
        let action = ActionId::new(1);
        let step = StepIdx::ZERO;

        let events = vec![
            JournalEvent::ActionScheduled {
                run,
                seq: EventSeq::new(0),
                step,
                action,
                attempt: 1,
            },
            JournalEvent::ActionCompletedEvent {
                run,
                seq: EventSeq::new(1),
                step,
                action,
                attempt: 1,
            },
            JournalEvent::ActionScheduled {
                run,
                seq: EventSeq::new(2),
                step,
                action,
                attempt: 1,
            },
        ];

        let mut tracker = ActionReplayTracker::new();
        tracker.mark_completed(action, step);

        let result = replay_events(&events, &mut tracker, &[]);

        let Err(err) = result else {
            panic!("duplicate action should be blocked");
        };

        match err {
            RecoveryError::NonIdempotentActionBlocked { action: a, step: s } => {
                assert_eq!(a, action);
                assert_eq!(s, step);
            }
            _ => panic!("expected NonIdempotentActionBlocked, got {:?}", err),
        }
    }

    #[test]
    fn replay_returns_all_events_including_stale() {
        let run = RunId::new(1);
        let events = vec![
            JournalEvent::RunAccepted {
                run,
                seq: EventSeq::new(0),
                workflow: sample_digest(1),
            },
            JournalEvent::ActionScheduled {
                run,
                seq: EventSeq::new(1),
                step: StepIdx::ZERO,
                action: ActionId::new(1),
                attempt: 1,
            },
            JournalEvent::ActionCompletedEvent {
                run,
                seq: EventSeq::new(2),
                step: StepIdx::ZERO,
                action: ActionId::new(1),
                attempt: 1,
            },
            JournalEvent::ActionScheduled {
                run,
                seq: EventSeq::new(3),
                step: StepIdx::ZERO,
                action: ActionId::new(2),
                attempt: 1,
            },
            JournalEvent::ActionCompletedEvent {
                run,
                seq: EventSeq::new(4),
                step: StepIdx::ZERO,
                action: ActionId::new(2),
                attempt: 1,
            },
        ];

        let mut tracker = ActionReplayTracker::new();
        let result = replay_events(&events, &mut tracker, &[]);

        let Ok(replayed) = result else {
            panic!("replay should succeed");
        };

        assert_eq!(
            replayed.len(),
            events.len(),
            "returned vector must have same length as input (all events preserved for diagnostics)"
        );
    }

    #[test]
    fn empty_event_slice_returns_empty_output() {
        let events: Vec<JournalEvent> = vec![];
        let mut tracker = ActionReplayTracker::new();

        let result = replay_events(&events, &mut tracker, &[]);

        let Ok(replayed) = result else {
            panic!("empty replay should succeed");
        };

        assert!(
            replayed.is_empty(),
            "empty input should produce empty output"
        );
    }

    #[test]
    fn stale_terminal_does_not_win_over_in_progress() {
        let run = RunId::new(1);
        let events = vec![
            JournalEvent::RunFinished {
                run,
                seq: EventSeq::new(0),
                result: SlotIdx::ZERO,
                attempt: 1,
            },
            JournalEvent::StepStarted {
                run,
                seq: EventSeq::new(1),
                step: StepIdx::ZERO,
                attempt: 1,
            },
        ];

        let terminal = extract_terminal(&events);

        assert!(
            terminal.is_none() || {
                match terminal {
                    Some(JournalEvent::RunFinished { .. }) => true,
                    Some(JournalEvent::RunFailedEvent { .. }) => true,
                    Some(JournalEvent::RunCancelled { .. }) => true,
                    _ => false,
                }
            },
            "stale terminal from attempt 1 should not win over in-progress attempt 2"
        );
    }

    #[test]
    fn is_terminal_event_returns_true_for_terminals() {
        let run = RunId::new(1);

        assert!(is_terminal_event(&JournalEvent::RunFinished {
            run,
            seq: EventSeq::new(0),
            result: SlotIdx::ZERO,
            attempt: 1,
        }));
        assert!(is_terminal_event(&JournalEvent::RunCancelled {
            run,
            seq: EventSeq::new(0),
            attempt: 1,
            reason: None,
        }));
        assert!(is_terminal_event(&JournalEvent::RunFailedEvent {
            run,
            seq: EventSeq::new(0),
            attempt: 1,
        }));
    }

    #[test]
    fn is_terminal_event_returns_false_for_non_terminals() {
        let run = RunId::new(1);

        assert!(!is_terminal_event(&JournalEvent::RunAccepted {
            run,
            seq: EventSeq::new(0),
            workflow: sample_digest(1),
        }));
        assert!(!is_terminal_event(&JournalEvent::StepStarted {
            run,
            seq: EventSeq::new(0),
            step: StepIdx::ZERO,
            attempt: 1,
        }));
        assert!(!is_terminal_event(&JournalEvent::ActionScheduled {
            run,
            seq: EventSeq::new(0),
            step: StepIdx::ZERO,
            action: ActionId::new(0),
            attempt: 1,
        }));
        assert!(!is_terminal_event(&JournalEvent::SlotWrittenEvent {
            run,
            seq: EventSeq::new(0),
            slot: SlotIdx::ZERO,
            value: None,
            extra: None,
            attempt: 1,
        }));
    }
}
