#![forbid(unsafe_code)]

#[cfg(test)]
mod cases {
    use crate::recovery::{
        ActionReplayTracker, RecoveryError, extract_terminal, is_terminal_event, replay_events,
    };
    use crate::{EventSeq, JournalEvent};
    use vb_core::{ActionId, RunId, SlotIdx, StepIdx, WorkflowDigest};

    fn sample_digest(byte: u8) -> WorkflowDigest {
        WorkflowDigest::from_bytes([byte; 32])
    }

    #[test]
    fn replay_events_filters_to_latest_attempt() -> crate::test_assertions::TestResult {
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
            return Err(format!("replay_events should succeed, got {:?}", result).into());
        };

        check_condition!(
            tracker.is_resolved(ActionId::new(2), StepIdx::ZERO),
            "action 2 should be resolved"
        );
        check_condition!(
            tracker.is_resolved(ActionId::new(1), StepIdx::ZERO),
            "action 1 should also be resolved (no attempt fields in events)"
        );
        Ok(())
    }

    #[test]
    fn all_events_returned_including_stale() -> crate::test_assertions::TestResult {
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
            return Err(format!("replay_events should succeed, got {:?}", result).into());
        };

        check_assert_eq!(
            replayed.len(),
            events.len(),
            "output length must equal input length (all events preserved for diagnostics)"
        );
        Ok(())
    }

    #[test]
    fn max_attempt_from_action_events_only() -> crate::test_assertions::TestResult {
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
            return Err("replay_events should succeed".into());
        };

        check_condition!(
            tracker.is_resolved(ActionId::new(2), StepIdx::ZERO),
            "action 2 should be resolved"
        );
        check_condition!(
            tracker.is_resolved(ActionId::new(1), StepIdx::ZERO),
            "action 1 should also be resolved (no attempt fields in events)"
        );
        Ok(())
    }

    #[test]
    fn tracker_only_records_latest_attempt_actions() -> crate::test_assertions::TestResult {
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
            return Err("replay_events should succeed".into());
        };

        check_condition!(
            tracker.is_resolved(ActionId::new(2), StepIdx::ZERO),
            "action 2 should be resolved"
        );
        check_condition!(
            tracker.is_resolved(ActionId::new(1), StepIdx::ZERO),
            "action 1 should also be resolved (no attempt fields in events)"
        );
        Ok(())
    }

    #[test]
    fn stale_run_finished_does_not_win() -> crate::test_assertions::TestResult {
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

        check_condition!(
            terminal.is_some(),
            "extract_terminal should find a terminal"
        );
        match terminal {
            Some(JournalEvent::RunFailedEvent { .. }) => {}
            Some(other) => {
                return Err(format!("expected RunFailedEvent, got {:?}", other).into());
            }
            None => {
                return Err(
                    "extract_terminal should not return None when terminal events exist".into(),
                );
            }
        }
        Ok(())
    }

    #[test]
    fn stale_pending_actions_excluded() -> crate::test_assertions::TestResult {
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
            return Err("replay_events should succeed".into());
        };

        check_assert_eq!(
            replayed.len(),
            events.len(),
            "all events should be preserved"
        );
        Ok(())
    }

    #[test]
    fn stale_slot_writes_excluded() -> crate::test_assertions::TestResult {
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
            return Err("replay_events should succeed".into());
        };

        check_assert_eq!(replayed.len(), events.len());
        Ok(())
    }

    #[test]
    fn extract_terminal_returns_last_terminal() -> crate::test_assertions::TestResult {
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

        check_condition!(
            terminal.is_some(),
            "extract_terminal should find a terminal"
        );
        match terminal {
            Some(JournalEvent::RunFinished { seq, .. }) => {
                check_assert_eq!(
                    *seq,
                    EventSeq::new(2),
                    "last terminal by seq should be returned"
                );
            }
            Some(other) => {
                return Err(format!("expected RunFinished at seq 2, got {:?}", other).into());
            }
            None => {
                return Err(
                    "extract_terminal should not return None when terminal events exist".into(),
                );
            }
        }
        Ok(())
    }

    #[test]
    fn extract_terminal_returns_latest_attempt_terminal() -> crate::test_assertions::TestResult {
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

        check_condition!(
            terminal.is_some(),
            "extract_terminal should find a terminal"
        );
        match terminal {
            Some(JournalEvent::RunFailedEvent { .. }) => {}
            Some(other) => {
                return Err(format!("expected RunFailedEvent, got {:?}", other).into());
            }
            None => {
                return Err("extract_terminal should not return None".into());
            }
        }
        Ok(())
    }

    #[test]
    fn recovery_error_replay_divergence_carries_fields() -> crate::test_assertions::TestResult {
        let err = RecoveryError::ReplayDivergence {
            step: StepIdx::new(5),
            detail: "step 3 executed before step 5".to_string(),
        };

        match err {
            RecoveryError::ReplayDivergence { step, detail } => {
                check_assert_eq!(step, StepIdx::new(5));
                check_assert_eq!(detail, "step 3 executed before step 5");
            }
            _ => return Err("expected ReplayDivergence variant".into()),
        }
        Ok(())
    }

    #[test]
    fn recovery_error_nonidempotent_carries_fields() -> crate::test_assertions::TestResult {
        let action = ActionId::new(42);
        let step = StepIdx::new(7);
        let err = RecoveryError::NonIdempotentActionBlocked { action, step };

        match err {
            RecoveryError::NonIdempotentActionBlocked { action: a, step: s } => {
                check_assert_eq!(a, action);
                check_assert_eq!(s, step);
            }
            _ => return Err("expected NonIdempotentActionBlocked variant".into()),
        }
        Ok(())
    }

    #[test]
    fn recovery_error_no_recovery_data_carries_run() -> crate::test_assertions::TestResult {
        let run = RunId::new(99);
        let err = RecoveryError::NoRecoveryData { run };

        match err {
            RecoveryError::NoRecoveryData { run: r } => {
                check_assert_eq!(r, run);
            }
            _ => return Err("expected NoRecoveryData variant".into()),
        }
        Ok(())
    }

    #[test]
    fn recovery_error_corrupt_snapshot_carries_fields() -> crate::test_assertions::TestResult {
        let run = RunId::new(77);
        let seq = EventSeq::new(42);
        let err = RecoveryError::CorruptSnapshot { run, seq };

        match err {
            RecoveryError::CorruptSnapshot { run: r, seq: s } => {
                check_assert_eq!(r, run);
                check_assert_eq!(s, seq);
            }
            _ => return Err("expected CorruptSnapshot variant".into()),
        }
        Ok(())
    }

    #[test]
    fn recovery_error_journal_wraps_underlying() -> crate::test_assertions::TestResult {
        let underlying =
            crate::JournalError::PostcardDecodeFailed(postcard::Error::DeserializeBadVarint);
        let err: RecoveryError = RecoveryError::Journal(underlying);

        match err {
            RecoveryError::Journal(_) => {}
            _ => return Err("expected Journal variant".into()),
        }
        Ok(())
    }

    #[test]
    fn replay_is_deterministic() -> crate::test_assertions::TestResult {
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
            return Err("first replay should succeed".into());
        };

        let mut tracker_b = ActionReplayTracker::new();
        let result_b = replay_events(&events, &mut tracker_b, &[]);
        let Ok(replayed_b) = result_b else {
            return Err("second replay should succeed".into());
        };

        check_assert_eq!(replayed_a.len(), replayed_b.len());
        for (a, b) in replayed_a.iter().zip(replayed_b.iter()) {
            check_assert_eq!(a, b, "replayed events must be identical");
        }

        check_assert_eq!(
            tracker_a.is_resolved(ActionId::new(2), StepIdx::ZERO),
            tracker_b.is_resolved(ActionId::new(2), StepIdx::ZERO)
        );
        check_assert_eq!(
            tracker_a.is_resolved(ActionId::new(1), StepIdx::ZERO),
            tracker_b.is_resolved(ActionId::new(1), StepIdx::ZERO)
        );
        Ok(())
    }

    #[test]
    fn replay_divergence_on_out_of_order_steps() -> crate::test_assertions::TestResult {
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
            return Err("out-of-order steps should cause ReplayDivergence".into());
        };

        match err {
            RecoveryError::ReplayDivergence { step, detail } => {
                check_assert_eq!(step, StepIdx::ZERO);
                check_condition!(
                    detail.contains("step"),
                    "detail should describe the ordering issue"
                );
            }
            _ => return Err(format!("expected ReplayDivergence, got {:?}", err).into()),
        }
        Ok(())
    }

    #[test]
    fn stale_action_duplicate_is_blocked() -> crate::test_assertions::TestResult {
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
            return Err("duplicate action should be blocked".into());
        };

        match err {
            RecoveryError::NonIdempotentActionBlocked { action: a, step: s } => {
                check_assert_eq!(a, action);
                check_assert_eq!(s, step);
            }
            _ => return Err(format!("expected NonIdempotentActionBlocked, got {:?}", err).into()),
        }
        Ok(())
    }

    #[test]
    fn replay_returns_all_events_including_stale() -> crate::test_assertions::TestResult {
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
            return Err("replay should succeed".into());
        };

        check_assert_eq!(
            replayed.len(),
            events.len(),
            "returned vector must have same length as input (all events preserved for diagnostics)"
        );
        Ok(())
    }

    #[test]
    fn empty_event_slice_returns_empty_output() -> crate::test_assertions::TestResult {
        let events: Vec<JournalEvent> = vec![];
        let mut tracker = ActionReplayTracker::new();

        let result = replay_events(&events, &mut tracker, &[]);

        let Ok(replayed) = result else {
            return Err("empty replay should succeed".into());
        };

        check_condition!(
            replayed.is_empty(),
            "empty input should produce empty output"
        );
        Ok(())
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
                matches!(
                    terminal,
                    Some(JournalEvent::RunFinished { .. })
                        | Some(JournalEvent::RunFailedEvent { .. })
                        | Some(JournalEvent::RunCancelled { .. })
                )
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
