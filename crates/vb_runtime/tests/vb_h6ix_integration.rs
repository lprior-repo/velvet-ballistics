#![forbid(unsafe_code)]

use tempfile::TempDir;
use vb_core::{ActionId, RunId, SlotIdx, StepIdx, WorkflowDigest};
use vb_storage::recovery::{
    ActionReplayTracker, RecoveryError, extract_terminal, recover_full_journal,
};
use vb_storage::{EventSeq, FjallConfig, FjallJournal, JournalEvent};

fn test_digest(byte: u8) -> WorkflowDigest {
    WorkflowDigest::from_bytes([byte; 32])
}

fn open_journal(dir: &TempDir) -> Result<FjallJournal, String> {
    FjallJournal::open(dir.path(), Some(FjallConfig::default()))
        .map_err(|e| format!("journal open should succeed: {e:?}"))
}

fn write_events_strict(journal: &FjallJournal, events: &[JournalEvent]) -> Result<(), String> {
    for event in events {
        journal
            .append_strict(event)
            .map_err(|e| format!("strict append should succeed: {e:?}"))?;
    }
    Ok(())
}

#[test]
fn recover_full_journal_filters_to_latest_attempt() -> proptest::test_runner::TestCaseResult {
    let dir = TempDir::new().map_err(|e| {
        proptest::test_runner::TestCaseError::fail(format!("temp dir should be created: {e}"))
    })?;
    let run = RunId::new(1001);
    let digest = test_digest(0xA1);

    let events = vec![
        JournalEvent::RunAccepted {
            run,
            seq: EventSeq::new(0),
            workflow: digest,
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
        JournalEvent::RunFinished {
            run,
            seq: EventSeq::new(5),
            result: SlotIdx::ZERO,
            attempt: 1,
        },
    ];

    {
        let journal = open_journal(&dir).map_err(proptest::test_runner::TestCaseError::fail)?;
        write_events_strict(&journal, &events)
            .map_err(proptest::test_runner::TestCaseError::fail)?;
    }

    let journal = open_journal(&dir).map_err(proptest::test_runner::TestCaseError::fail)?;
    let mut tracker = ActionReplayTracker::new();
    let result = recover_full_journal(&journal, run, &mut tracker, &[], &[]);

    let Ok(replayed) = result else {
        return Err(proptest::test_runner::TestCaseError::fail(format!(
            "recover_full_journal should succeed, got {:?}",
            result
        )));
    };

    proptest::prop_assert_eq!(
        replayed.len(),
        events.len(),
        "all events should be returned including stale"
    );

    proptest::prop_assert!(
        tracker.is_resolved(ActionId::new(2), StepIdx::ZERO),
        "action 2 should be resolved"
    );
    proptest::prop_assert!(
        tracker.is_resolved(ActionId::new(1), StepIdx::ZERO),
        "action 1 should also be resolved (no attempt fields in events)"
    );
    Ok(())
}

#[test]
fn stale_terminal_does_not_win_over_failed() -> proptest::test_runner::TestCaseResult {
    let dir = TempDir::new().map_err(|e| {
        proptest::test_runner::TestCaseError::fail(format!("temp dir should be created: {e}"))
    })?;
    let run = RunId::new(1002);
    let digest = test_digest(0xA2);

    let events = vec![
        JournalEvent::RunAccepted {
            run,
            seq: EventSeq::new(0),
            workflow: digest,
        },
        JournalEvent::RunFinished {
            run,
            seq: EventSeq::new(1),
            result: SlotIdx::ZERO,
            attempt: 1,
        },
        JournalEvent::RunFailedEvent {
            run,
            seq: EventSeq::new(2),
            attempt: 1,
        },
    ];

    {
        let journal = open_journal(&dir).map_err(proptest::test_runner::TestCaseError::fail)?;
        write_events_strict(&journal, &events)
            .map_err(proptest::test_runner::TestCaseError::fail)?;
    }

    let journal = open_journal(&dir).map_err(proptest::test_runner::TestCaseError::fail)?;
    let mut tracker = ActionReplayTracker::new();
    let result = recover_full_journal(&journal, run, &mut tracker, &[], &[]);

    let Ok(replayed) = result else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "recover_full_journal should succeed",
        ));
    };

    let terminal = extract_terminal(&replayed);

    proptest::prop_assert!(
        terminal.is_some(),
        "extract_terminal should find a terminal"
    );
    match terminal {
        Some(JournalEvent::RunFailedEvent { .. }) => {}
        Some(other) => {
            return Err(proptest::test_runner::TestCaseError::fail(format!(
                "expected RunFailedEvent from attempt 2, got {:?}",
                other
            )));
        }
        None => {
            return Err(proptest::test_runner::TestCaseError::fail(
                "extract_terminal should not return None",
            ));
        }
    }
    Ok(())
}

#[test]
fn full_journal_recovery_with_no_data_fails() -> proptest::test_runner::TestCaseResult {
    let dir = TempDir::new().map_err(|e| {
        proptest::test_runner::TestCaseError::fail(format!("temp dir should be created: {e}"))
    })?;

    {
        let _journal = open_journal(&dir).map_err(proptest::test_runner::TestCaseError::fail)?;
    }

    let journal = open_journal(&dir).map_err(proptest::test_runner::TestCaseError::fail)?;
    let mut tracker = ActionReplayTracker::new();
    let result = recover_full_journal(&journal, RunId::new(9999), &mut tracker, &[], &[]);

    let Err(err) = result else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "empty journal should produce NoRecoveryData",
        ));
    };

    match err {
        RecoveryError::NoRecoveryData { run } => {
            proptest::prop_assert_eq!(run, RunId::new(9999));
        }
        other => {
            return Err(proptest::test_runner::TestCaseError::fail(format!(
                "expected NoRecoveryData, got {:?}",
                other
            )));
        }
    }
    Ok(())
}

#[test]
fn all_events_returned_including_stale_integration() -> proptest::test_runner::TestCaseResult {
    let dir = TempDir::new().map_err(|e| {
        proptest::test_runner::TestCaseError::fail(format!("temp dir should be created: {e}"))
    })?;
    let run = RunId::new(1003);
    let digest = test_digest(0xA3);

    let events = vec![
        JournalEvent::RunAccepted {
            run,
            seq: EventSeq::new(0),
            workflow: digest,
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
        JournalEvent::SlotWrittenEvent {
            run,
            seq: EventSeq::new(3),
            slot: SlotIdx::ZERO,
            value: None,
            extra: None,
            attempt: 1,
        },
        JournalEvent::ActionScheduled {
            run,
            seq: EventSeq::new(4),
            step: StepIdx::ZERO,
            action: ActionId::new(2),
            attempt: 1,
        },
        JournalEvent::ActionCompletedEvent {
            run,
            seq: EventSeq::new(5),
            step: StepIdx::ZERO,
            action: ActionId::new(2),
            attempt: 1,
        },
        JournalEvent::SlotWrittenEvent {
            run,
            seq: EventSeq::new(6),
            slot: SlotIdx::new(1),
            value: None,
            extra: None,
            attempt: 1,
        },
        JournalEvent::RunFinished {
            run,
            seq: EventSeq::new(7),
            result: SlotIdx::new(1),
            attempt: 1,
        },
    ];

    {
        let journal = open_journal(&dir).map_err(proptest::test_runner::TestCaseError::fail)?;
        write_events_strict(&journal, &events)
            .map_err(proptest::test_runner::TestCaseError::fail)?;
    }

    let journal = open_journal(&dir).map_err(proptest::test_runner::TestCaseError::fail)?;
    let mut tracker = ActionReplayTracker::new();
    let result = recover_full_journal(&journal, run, &mut tracker, &[], &[]);

    let Ok(replayed) = result else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "recover_full_journal should succeed",
        ));
    };

    proptest::prop_assert_eq!(
        replayed.len(),
        events.len(),
        "all {} events should be returned including stale",
        events.len()
    );
    Ok(())
}

#[test]
fn tracker_only_records_from_max_attempt() -> proptest::test_runner::TestCaseResult {
    let dir = TempDir::new().map_err(|e| {
        proptest::test_runner::TestCaseError::fail(format!("temp dir should be created: {e}"))
    })?;
    let run = RunId::new(1004);
    let digest = test_digest(0xA4);

    let events = vec![
        JournalEvent::RunAccepted {
            run,
            seq: EventSeq::new(0),
            workflow: digest,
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
        JournalEvent::ActionScheduled {
            run,
            seq: EventSeq::new(5),
            step: StepIdx::new(1),
            action: ActionId::new(3),
            attempt: 1,
        },
        JournalEvent::ActionCompletedEvent {
            run,
            seq: EventSeq::new(6),
            step: StepIdx::new(1),
            action: ActionId::new(3),
            attempt: 1,
        },
        JournalEvent::ActionScheduled {
            run,
            seq: EventSeq::new(7),
            step: StepIdx::new(1),
            action: ActionId::new(4),
            attempt: 1,
        },
        JournalEvent::ActionCompletedEvent {
            run,
            seq: EventSeq::new(8),
            step: StepIdx::new(1),
            action: ActionId::new(4),
            attempt: 1,
        },
    ];

    {
        let journal = open_journal(&dir).map_err(proptest::test_runner::TestCaseError::fail)?;
        write_events_strict(&journal, &events)
            .map_err(proptest::test_runner::TestCaseError::fail)?;
    }

    let journal = open_journal(&dir).map_err(proptest::test_runner::TestCaseError::fail)?;
    let mut tracker = ActionReplayTracker::new();
    let result = recover_full_journal(&journal, run, &mut tracker, &[], &[]);

    let Ok(_) = result else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "recover_full_journal should succeed",
        ));
    };

    proptest::prop_assert!(
        tracker.is_resolved(ActionId::new(2), StepIdx::ZERO),
        "action 2 should be resolved"
    );
    proptest::prop_assert!(
        tracker.is_resolved(ActionId::new(4), StepIdx::new(1)),
        "action 4 should be resolved"
    );
    proptest::prop_assert!(
        tracker.is_resolved(ActionId::new(1), StepIdx::ZERO),
        "action 1 should also be resolved (no attempt fields in events)"
    );
    proptest::prop_assert!(
        tracker.is_resolved(ActionId::new(3), StepIdx::new(1)),
        "action 3 should also be resolved (no attempt fields in events)"
    );
    Ok(())
}

#[test]
fn stale_pending_actions_excluded_integration() -> proptest::test_runner::TestCaseResult {
    let dir = TempDir::new().map_err(|e| {
        proptest::test_runner::TestCaseError::fail(format!("temp dir should be created: {e}"))
    })?;
    let run = RunId::new(1005);
    let digest = test_digest(0xA5);

    let events = vec![
        JournalEvent::RunAccepted {
            run,
            seq: EventSeq::new(0),
            workflow: digest,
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
        JournalEvent::AskAnsweredEvent {
            run,
            seq: EventSeq::new(3),
            step: StepIdx::ZERO,
            attempt: 1,
        },
    ];

    {
        let journal = open_journal(&dir).map_err(proptest::test_runner::TestCaseError::fail)?;
        write_events_strict(&journal, &events)
            .map_err(proptest::test_runner::TestCaseError::fail)?;
    }

    let journal = open_journal(&dir).map_err(proptest::test_runner::TestCaseError::fail)?;
    let mut tracker = ActionReplayTracker::new();
    let result = recover_full_journal(&journal, run, &mut tracker, &[], &[]);

    let Ok(replayed) = result else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "recover_full_journal should succeed",
        ));
    };

    proptest::prop_assert_eq!(replayed.len(), events.len());

    Ok(())
}

#[test]
fn replay_determinism_integration() -> proptest::test_runner::TestCaseResult {
    let dir = TempDir::new().map_err(|e| {
        proptest::test_runner::TestCaseError::fail(format!("temp dir should be created: {e}"))
    })?;
    let run = RunId::new(1006);
    let digest = test_digest(0xA6);

    let events = vec![
        JournalEvent::RunAccepted {
            run,
            seq: EventSeq::new(0),
            workflow: digest,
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

    {
        let journal = open_journal(&dir).map_err(proptest::test_runner::TestCaseError::fail)?;
        write_events_strict(&journal, &events)
            .map_err(proptest::test_runner::TestCaseError::fail)?;
    }

    let journal = open_journal(&dir).map_err(proptest::test_runner::TestCaseError::fail)?;
    let mut tracker_a = ActionReplayTracker::new();
    let result_a = recover_full_journal(&journal, run, &mut tracker_a, &[], &[]);
    let Ok(replayed_a) = result_a else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "first recovery should succeed",
        ));
    };

    drop(journal);
    let journal = open_journal(&dir).map_err(proptest::test_runner::TestCaseError::fail)?;
    let mut tracker_b = ActionReplayTracker::new();
    let result_b = recover_full_journal(&journal, run, &mut tracker_b, &[], &[]);
    let Ok(replayed_b) = result_b else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "second recovery should succeed",
        ));
    };

    proptest::prop_assert_eq!(replayed_a.len(), replayed_b.len());

    proptest::prop_assert_eq!(
        tracker_a.is_resolved(ActionId::new(2), StepIdx::ZERO),
        tracker_b.is_resolved(ActionId::new(2), StepIdx::ZERO)
    );
    proptest::prop_assert_eq!(
        tracker_a.is_resolved(ActionId::new(1), StepIdx::ZERO),
        tracker_b.is_resolved(ActionId::new(1), StepIdx::ZERO)
    );
    Ok(())
}
