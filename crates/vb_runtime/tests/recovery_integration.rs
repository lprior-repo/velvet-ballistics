#![forbid(unsafe_code)]

use tempfile::TempDir;
use vb_core::{ActionId, RunId, SlotIdx, StepIdx, WorkflowDigest};
use vb_storage::recovery::{
    ActionReplayTracker, RecoveryError, RecoveryHydration, RecoveryTerminalState, extract_terminal,
    is_terminal_event, recover_full_journal, recover_runtime_summary,
};
use vb_storage::{
    EventSeq, FjallConfig, FjallJournal, JournalEvent, JournalWriterQueue, StorageLimits,
};

fn test_digest(byte: u8) -> WorkflowDigest {
    WorkflowDigest::from_bytes([byte; 32])
}

fn open_journal(dir: &TempDir) -> Result<FjallJournal, Box<dyn std::error::Error>> {
    Ok(FjallJournal::open(
        dir.path(),
        Some(FjallConfig::default()),
    )?)
}

fn build_full_run_events(run: RunId, digest: WorkflowDigest) -> Vec<JournalEvent> {
    let mut events = Vec::new();
    let mut seq = 0u64;

    events.push(JournalEvent::RunAccepted {
        run,
        seq: EventSeq::new(seq),
        workflow: digest,
    });
    seq = seq.saturating_add(1);

    events.push(JournalEvent::StepStarted {
        run,
        seq: EventSeq::new(seq),
        step: StepIdx::new(0),
        attempt: 1,
    });
    seq = seq.saturating_add(1);

    events.push(JournalEvent::SlotWrittenEvent {
        run,
        seq: EventSeq::new(seq),
        slot: SlotIdx::new(0),
        value: None,
        extra: None,
        attempt: 1,
    });
    seq = seq.saturating_add(1);

    events.push(JournalEvent::SlotWrittenEvent {
        run,
        seq: EventSeq::new(seq),
        slot: SlotIdx::new(1),
        value: None,
        extra: None,
        attempt: 1,
    });
    seq = seq.saturating_add(1);

    events.push(JournalEvent::StepSucceeded {
        run,
        seq: EventSeq::new(seq),
        step: StepIdx::new(0),
        output: SlotIdx::new(1),
    });
    seq = seq.saturating_add(1);

    events.push(JournalEvent::StepStarted {
        run,
        seq: EventSeq::new(seq),
        step: StepIdx::new(1),
        attempt: 1,
    });
    seq = seq.saturating_add(1);

    events.push(JournalEvent::SlotWrittenEvent {
        run,
        seq: EventSeq::new(seq),
        slot: SlotIdx::new(2),
        value: None,
        extra: None,
        attempt: 1,
    });
    seq = seq.saturating_add(1);

    events.push(JournalEvent::StepSucceeded {
        run,
        seq: EventSeq::new(seq),
        step: StepIdx::new(1),
        output: SlotIdx::new(2),
    });
    seq = seq.saturating_add(1);

    events.push(JournalEvent::RunFinished {
        run,
        seq: EventSeq::new(seq),
        result: SlotIdx::new(2),
        attempt: 1,
    });

    events
}

fn write_events_strict(
    journal: &FjallJournal,
    events: &[JournalEvent],
) -> Result<(), Box<dyn std::error::Error>> {
    for event in events {
        journal.append_strict(event)?;
    }
    Ok(())
}

#[test]
fn full_round_trip_recovery_reads_all_events_in_order() -> Result<(), Box<dyn std::error::Error>> {
    let dir = TempDir::new()?;
    let run = RunId::new(100);
    let digest = test_digest(0xAA);
    let original_events = build_full_run_events(run, digest);

    {
        let journal = open_journal(&dir)?;
        write_events_strict(&journal, &original_events)?;
    }

    let journal = open_journal(&dir)?;
    let recovered = journal.events_for_run(run)?;

    assert_eq!(
        recovered.len(),
        original_events.len(),
        "recovered event count must match original"
    );

    for (i, (original, recovered_event)) in original_events.iter().zip(recovered.iter()).enumerate()
    {
        assert_eq!(
            original, recovered_event,
            "event at index {i} must match after recovery"
        );
    }
    Ok(())
}

#[test]
fn full_round_trip_recovery_reconstructs_summary() -> Result<(), Box<dyn std::error::Error>> {
    let dir = TempDir::new()?;
    let run = RunId::new(101);
    let digest = test_digest(0xBB);
    let events = build_full_run_events(run, digest);

    {
        let journal = open_journal(&dir)?;
        write_events_strict(&journal, &events)?;
    }

    let journal = open_journal(&dir)?;
    let hydration = recover_runtime_summary(&journal, run)?;

    match hydration {
        RecoveryHydration::Summary(summary) => {
            assert_eq!(summary.run, run);
            assert_eq!(summary.workflow, Some(digest));
            assert_eq!(summary.steps_started, 2, "two StepStarted events");
            assert_eq!(summary.steps_succeeded, 2, "two StepSucceeded events");
            assert_eq!(summary.slots_written, 3, "three SlotWritten events");
            assert_eq!(
                summary.terminal,
                Some(RecoveryTerminalState::Finished {
                    result: SlotIdx::new(2)
                }),
                "run should be finished with result slot 2"
            );
        }
        RecoveryHydration::FrameSeed(_) => {
            return Err("expected Summary hydration, got FrameSeed".into());
        }
        other => return Err(format!("expected Summary hydration, got {other:?}").into()),
    }
    Ok(())
}

#[test]
fn full_round_trip_recovery_detects_slot_writes() -> Result<(), Box<dyn std::error::Error>> {
    let dir = TempDir::new()?;
    let run = RunId::new(102);
    let digest = test_digest(0xCC);

    {
        let journal = open_journal(&dir)?;
        let events = build_full_run_events(run, digest);
        write_events_strict(&journal, &events)?;
    }

    let journal = open_journal(&dir)?;
    let recovered = journal.events_for_run(run)?;

    let mut slot_count = 0u64;
    let mut slot_indices = Vec::new();
    for event in &recovered {
        if let JournalEvent::SlotWrittenEvent { slot, .. } = event {
            slot_count = slot_count.saturating_add(1);
            slot_indices.push(slot.get());
        }
    }

    assert_eq!(slot_count, 3, "three slot writes expected");
    assert_eq!(slot_indices.len(), 3);
    assert_eq!(slot_indices.first().copied(), Some(0), "slot 0");
    assert_eq!(slot_indices.get(1).copied(), Some(1), "slot 1");
    assert_eq!(slot_indices.get(2).copied(), Some(2), "slot 2");
    Ok(())
}

#[test]
fn partial_write_recovery_reads_events_written_before_crash()
-> Result<(), Box<dyn std::error::Error>> {
    let dir = TempDir::new()?;
    let run = RunId::new(200);
    let digest = test_digest(0xDD);

    let partial_events = {
        let all = build_full_run_events(run, digest);
        let mut partial = Vec::new();
        for (i, event) in all.iter().enumerate() {
            if i >= 4 {
                break;
            }
            partial.push(event.clone());
        }
        partial
    };

    {
        let journal = open_journal(&dir)?;
        write_events_strict(&journal, &partial_events)?;
    }

    let journal = open_journal(&dir)?;
    let recovered = journal.events_for_run(run)?;

    assert_eq!(
        recovered.len(),
        partial_events.len(),
        "recovered partial event count must match"
    );

    for (i, (original, recovered_event)) in partial_events.iter().zip(recovered.iter()).enumerate()
    {
        assert_eq!(
            original, recovered_event,
            "partial event at index {i} must match"
        );
    }
    Ok(())
}

#[test]
fn partial_write_recovery_detects_incomplete_state() -> Result<(), Box<dyn std::error::Error>> {
    let dir = TempDir::new()?;
    let run = RunId::new(201);
    let digest = test_digest(0xEE);

    let partial_events = vec![
        JournalEvent::RunAccepted {
            run,
            seq: EventSeq::new(0),
            workflow: digest,
        },
        JournalEvent::StepStarted {
            run,
            seq: EventSeq::new(1),
            step: StepIdx::new(0),
            attempt: 1,
        },
    ];

    {
        let journal = open_journal(&dir)?;
        write_events_strict(&journal, &partial_events)?;
    }

    let journal = open_journal(&dir)?;
    let recovered = journal.events_for_run(run)?;

    let terminal = extract_terminal(&recovered);
    assert!(
        terminal.is_none(),
        "partial run must not have a terminal event"
    );

    let hydration = recover_runtime_summary(&journal, run)?;

    match hydration {
        RecoveryHydration::Summary(summary) => {
            assert!(
                summary.terminal.is_none(),
                "partial run summary must have no terminal state"
            );
            assert_eq!(summary.steps_started, 1);
            assert_eq!(summary.steps_succeeded, 0);
        }
        RecoveryHydration::FrameSeed(_) => {
            return Err("expected Summary hydration for partial run".into());
        }
        other => {
            return Err(
                format!("expected Summary hydration for partial run, got {other:?}").into(),
            );
        }
    }
    Ok(())
}

#[test]
fn partial_write_with_only_run_accepted_is_recoverable() -> Result<(), Box<dyn std::error::Error>> {
    let dir = TempDir::new()?;
    let run = RunId::new(202);
    let digest = test_digest(0xFF);

    {
        let journal = open_journal(&dir)?;
        journal.append_strict(&JournalEvent::RunAccepted {
            run,
            seq: EventSeq::new(0),
            workflow: digest,
        })?;
    }

    let journal = open_journal(&dir)?;
    let recovered = journal.events_for_run(run)?;

    assert_eq!(recovered.len(), 1);
    assert!(matches!(
        recovered.first(),
        Some(JournalEvent::RunAccepted { .. })
    ));

    let hydration = recover_runtime_summary(&journal, run)?;
    match hydration {
        RecoveryHydration::Summary(summary) => {
            assert_eq!(summary.run, run);
            assert_eq!(summary.workflow, Some(digest));
            assert_eq!(summary.steps_started, 0);
            assert_eq!(summary.terminal, None);
        }
        RecoveryHydration::FrameSeed(_) => {
            return Err("expected Summary hydration".into());
        }
        other => return Err(format!("expected Summary hydration, got {other:?}").into()),
    }
    Ok(())
}

#[test]
fn strict_durability_survives_immediate_reopen() -> Result<(), Box<dyn std::error::Error>> {
    let dir = TempDir::new()?;
    let run = RunId::new(300);
    let digest = test_digest(0x11);

    let events = vec![
        JournalEvent::RunAccepted {
            run,
            seq: EventSeq::new(0),
            workflow: digest,
        },
        JournalEvent::StepStarted {
            run,
            seq: EventSeq::new(1),
            step: StepIdx::new(0),
            attempt: 1,
        },
        JournalEvent::SlotWrittenEvent {
            run,
            seq: EventSeq::new(2),
            slot: SlotIdx::new(0),
            value: None,
            extra: None,
            attempt: 1,
        },
        JournalEvent::StepSucceeded {
            run,
            seq: EventSeq::new(3),
            step: StepIdx::new(0),
            output: SlotIdx::new(0),
        },
    ];

    {
        let journal = open_journal(&dir)?;
        write_events_strict(&journal, &events)?;
    }

    let journal = open_journal(&dir)?;
    let recovered = journal.events_for_run(run)?;

    assert_eq!(recovered.len(), events.len());
    for (i, (original, recovered_event)) in events.iter().zip(recovered.iter()).enumerate() {
        assert_eq!(original, recovered_event, "strict event {i} must match");
    }
    Ok(())
}

#[test]
fn journaled_durability_appears_after_flush() -> Result<(), Box<dyn std::error::Error>> {
    let dir = TempDir::new()?;
    let run = RunId::new(301);
    let digest = test_digest(0x22);

    let events = vec![
        JournalEvent::RunAccepted {
            run,
            seq: EventSeq::new(0),
            workflow: digest,
        },
        JournalEvent::StepStarted {
            run,
            seq: EventSeq::new(1),
            step: StepIdx::new(0),
            attempt: 1,
        },
    ];

    {
        let journal = open_journal(&dir)?;
        let queue = JournalWriterQueue::new(64, 16, StorageLimits::DEFAULT)?;

        for event in &events {
            queue.enqueue_journaled(event.clone())?;
        }

        let report = queue.drain_all(&journal)?;
        assert_eq!(report.drained, 2, "both events should be drained");
        assert_eq!(report.written, 2, "both events should be written");
    }

    let journal = open_journal(&dir)?;
    let recovered = journal.events_for_run(run)?;

    assert_eq!(
        recovered.len(),
        events.len(),
        "journaled events must survive after flush and reopen"
    );
    for (i, (original, recovered_event)) in events.iter().zip(recovered.iter()).enumerate() {
        assert_eq!(
            original, recovered_event,
            "journaled event {i} must match after flush"
        );
    }
    Ok(())
}

#[test]
fn journaled_queue_shutdown_drains_all_events() -> Result<(), Box<dyn std::error::Error>> {
    let dir = TempDir::new()?;
    let run = RunId::new(302);
    let digest = test_digest(0x33);

    let events = vec![
        JournalEvent::RunAccepted {
            run,
            seq: EventSeq::new(0),
            workflow: digest,
        },
        JournalEvent::StepStarted {
            run,
            seq: EventSeq::new(1),
            step: StepIdx::new(0),
            attempt: 1,
        },
        JournalEvent::SlotWrittenEvent {
            run,
            seq: EventSeq::new(2),
            slot: SlotIdx::new(5),
            value: None,
            extra: None,
            attempt: 1,
        },
    ];

    {
        let journal = open_journal(&dir)?;
        let queue = JournalWriterQueue::new(64, 16, StorageLimits::DEFAULT)?;

        for event in &events {
            queue.enqueue_journaled(event.clone())?;
        }

        let report = queue.shutdown(&journal)?;
        assert_eq!(report.drained, 3, "all three events should be drained");
        assert_eq!(report.written, 3, "all three events should be written");
    }

    let journal = open_journal(&dir)?;
    let recovered = journal.events_for_run(run)?;
    assert_eq!(recovered.len(), events.len());
    Ok(())
}

#[test]
fn strict_batch_writes_are_atomic() -> Result<(), Box<dyn std::error::Error>> {
    let dir = TempDir::new()?;
    let run = RunId::new(303);
    let digest = test_digest(0x44);

    let events = build_full_run_events(run, digest);

    {
        let journal = open_journal(&dir)?;
        journal.append_strict_batch(&events)?;
    }

    let journal = open_journal(&dir)?;
    let recovered = journal.events_for_run(run)?;

    assert_eq!(recovered.len(), events.len());
    for (i, (original, recovered_event)) in events.iter().zip(recovered.iter()).enumerate() {
        assert_eq!(original, recovered_event, "batch event {i} must match");
    }
    Ok(())
}

#[test]
fn action_replay_tracker_reconstructs_from_events() -> Result<(), Box<dyn std::error::Error>> {
    let dir = TempDir::new()?;
    let run = RunId::new(400);
    let digest = test_digest(0x55);

    let events = vec![
        JournalEvent::RunAccepted {
            run,
            seq: EventSeq::new(0),
            workflow: digest,
        },
        JournalEvent::StepStarted {
            run,
            seq: EventSeq::new(1),
            step: StepIdx::new(0),
            attempt: 1,
        },
        JournalEvent::ActionScheduled {
            run,
            seq: EventSeq::new(2),
            step: StepIdx::new(0),
            action: ActionId::new(10),
            attempt: 1,
        },
        JournalEvent::ActionCompletedEvent {
            run,
            seq: EventSeq::new(3),
            step: StepIdx::new(0),
            action: ActionId::new(10),
            attempt: 1,
        },
        JournalEvent::SlotWrittenEvent {
            run,
            seq: EventSeq::new(4),
            slot: SlotIdx::new(0),
            value: None,
            extra: None,
            attempt: 1,
        },
        JournalEvent::StepSucceeded {
            run,
            seq: EventSeq::new(5),
            step: StepIdx::new(0),
            output: SlotIdx::new(0),
        },
    ];

    {
        let journal = open_journal(&dir)?;
        write_events_strict(&journal, &events)?;
    }

    let journal = open_journal(&dir)?;
    let mut tracker = ActionReplayTracker::new();
    let replayed = recover_full_journal(&journal, run, &mut tracker, &[], &[])?;

    assert_eq!(replayed.len(), events.len());

    assert!(
        tracker.is_resolved(ActionId::new(10), StepIdx::new(0)),
        "action 10 at step 0 should be resolved (completed)"
    );

    assert!(
        !tracker.is_resolved(ActionId::new(20), StepIdx::new(0)),
        "action 20 at step 0 should not be resolved"
    );
    Ok(())
}

#[test]
fn action_replay_tracker_tracks_failed_actions() -> Result<(), Box<dyn std::error::Error>> {
    let dir = TempDir::new()?;
    let run = RunId::new(401);
    let digest = test_digest(0x66);

    let events = vec![
        JournalEvent::RunAccepted {
            run,
            seq: EventSeq::new(0),
            workflow: digest,
        },
        JournalEvent::StepStarted {
            run,
            seq: EventSeq::new(1),
            step: StepIdx::new(0),
            attempt: 1,
        },
        JournalEvent::ActionScheduled {
            run,
            seq: EventSeq::new(2),
            step: StepIdx::new(0),
            action: ActionId::new(11),
            attempt: 1,
        },
        JournalEvent::ActionFailedEvent {
            run,
            seq: EventSeq::new(3),
            step: StepIdx::new(0),
            action: ActionId::new(11),
            attempt: 1,
        },
    ];

    {
        let journal = open_journal(&dir)?;
        write_events_strict(&journal, &events)?;
    }

    let journal = open_journal(&dir)?;
    let mut tracker = ActionReplayTracker::new();
    let replayed = recover_full_journal(&journal, run, &mut tracker, &[], &[])?;

    assert_eq!(replayed.len(), events.len());

    assert!(
        tracker.is_resolved(ActionId::new(11), StepIdx::new(0)),
        "action 11 at step 0 should be resolved (failed)"
    );
    Ok(())
}

#[test]
fn action_replay_blocks_duplicate_scheduled_action() -> Result<(), Box<dyn std::error::Error>> {
    let dir = TempDir::new()?;
    let run = RunId::new(402);
    let digest = test_digest(0x77);

    let events = vec![
        JournalEvent::RunAccepted {
            run,
            seq: EventSeq::new(0),
            workflow: digest,
        },
        JournalEvent::StepStarted {
            run,
            seq: EventSeq::new(1),
            step: StepIdx::new(0),
            attempt: 1,
        },
        JournalEvent::ActionScheduled {
            run,
            seq: EventSeq::new(2),
            step: StepIdx::new(0),
            action: ActionId::new(12),
            attempt: 1,
        },
        JournalEvent::ActionCompletedEvent {
            run,
            seq: EventSeq::new(3),
            step: StepIdx::new(0),
            action: ActionId::new(12),
            attempt: 1,
        },
        JournalEvent::ActionScheduled {
            run,
            seq: EventSeq::new(4),
            step: StepIdx::new(0),
            action: ActionId::new(12),
            attempt: 1,
        },
    ];

    {
        let journal = open_journal(&dir)?;
        write_events_strict(&journal, &events)?;
    }

    let journal = open_journal(&dir)?;
    let mut tracker = ActionReplayTracker::new();
    let result = recover_full_journal(&journal, run, &mut tracker, &[], &[]);

    assert!(
        result.is_err(),
        "recovery should fail when a completed action is rescheduled"
    );
    match result {
        Err(RecoveryError::NonIdempotentActionBlocked { action, step }) => {
            assert_eq!(action, ActionId::new(12));
            assert_eq!(step, StepIdx::new(0));
        }
        Err(other) => {
            return Err(format!("expected NonIdempotentActionBlocked, got: {other}").into());
        }
        Ok(_) => {
            return Err("recovery should have failed with NonIdempotentActionBlocked".into());
        }
    }
    Ok(())
}

#[test]
fn empty_run_returns_no_recovery_data() -> Result<(), Box<dyn std::error::Error>> {
    let dir = TempDir::new()?;
    let run = RunId::new(999);

    {
        let _journal = open_journal(&dir)?;
    }

    let journal = open_journal(&dir)?;
    let mut tracker = ActionReplayTracker::new();
    let result = recover_full_journal(&journal, run, &mut tracker, &[], &[]);

    assert!(
        result.is_err(),
        "recovery for a run with no events should fail"
    );
    match result {
        Err(RecoveryError::NoRecoveryData { run: found_run }) => {
            assert_eq!(found_run, run);
        }
        Err(other) => {
            return Err(format!("expected NoRecoveryData, got: {other}").into());
        }
        Ok(_) => {
            return Err("should have failed with NoRecoveryData".into());
        }
    }
    Ok(())
}

#[test]
fn terminal_event_identification_after_recovery() -> Result<(), Box<dyn std::error::Error>> {
    let dir = TempDir::new()?;
    let run = RunId::new(500);
    let digest = test_digest(0x88);

    let events = vec![
        JournalEvent::RunAccepted {
            run,
            seq: EventSeq::new(0),
            workflow: digest,
        },
        JournalEvent::StepStarted {
            run,
            seq: EventSeq::new(1),
            step: StepIdx::new(0),
            attempt: 1,
        },
        JournalEvent::StepSucceeded {
            run,
            seq: EventSeq::new(2),
            step: StepIdx::new(0),
            output: SlotIdx::new(0),
        },
        JournalEvent::RunFinished {
            run,
            seq: EventSeq::new(3),
            result: SlotIdx::new(0),
            attempt: 1,
        },
    ];

    {
        let journal = open_journal(&dir)?;
        write_events_strict(&journal, &events)?;
    }

    let journal = open_journal(&dir)?;
    let recovered = journal.events_for_run(run)?;

    let last = recovered.last().ok_or("should have at least one event")?;
    assert!(
        is_terminal_event(last),
        "last event must be terminal (RunFinished)"
    );

    let terminal = extract_terminal(&recovered);
    assert!(
        terminal.is_some(),
        "extract_terminal must find the RunFinished event"
    );
    if let Some(JournalEvent::RunFinished { result, .. }) = terminal {
        assert_eq!(*result, SlotIdx::new(0));
    } else {
        return Err("expected RunFinished terminal event".into());
    }
    Ok(())
}

#[test]
fn recovery_across_multiple_runs_is_isolated() -> Result<(), Box<dyn std::error::Error>> {
    let dir = TempDir::new()?;
    let run_a = RunId::new(600);
    let run_b = RunId::new(601);
    let digest_a = test_digest(0xA1);
    let digest_b = test_digest(0xB2);

    let events_a = vec![
        JournalEvent::RunAccepted {
            run: run_a,
            seq: EventSeq::new(0),
            workflow: digest_a,
        },
        JournalEvent::StepStarted {
            run: run_a,
            seq: EventSeq::new(1),
            step: StepIdx::new(0),
            attempt: 1,
        },
        JournalEvent::RunFinished {
            run: run_a,
            seq: EventSeq::new(2),
            result: SlotIdx::new(0),
            attempt: 1,
        },
    ];

    let events_b = vec![
        JournalEvent::RunAccepted {
            run: run_b,
            seq: EventSeq::new(0),
            workflow: digest_b,
        },
        JournalEvent::RunCancelled {
            run: run_b,
            seq: EventSeq::new(1),
            attempt: 1,
            reason: None,
        },
    ];

    {
        let journal = open_journal(&dir)?;
        write_events_strict(&journal, &events_a)?;
        write_events_strict(&journal, &events_b)?;
    }

    let journal = open_journal(&dir)?;

    let recovered_a = journal.events_for_run(run_a)?;
    assert_eq!(recovered_a.len(), 3);
    assert_eq!(recovered_a.first().map(|e| e.run_id()), Some(run_a));

    let recovered_b = journal.events_for_run(run_b)?;
    assert_eq!(recovered_b.len(), 2);
    assert_eq!(recovered_b.first().map(|e| e.run_id()), Some(run_b));

    let summary_a = recover_runtime_summary(&journal, run_a)?;
    let summary_b = recover_runtime_summary(&journal, run_b)?;

    match summary_a {
        RecoveryHydration::Summary(s) => {
            assert!(matches!(
                s.terminal,
                Some(RecoveryTerminalState::Finished { .. })
            ));
        }
        RecoveryHydration::FrameSeed(_) => {
            return Err("expected Summary".into());
        }
        other => return Err(format!("expected Summary, got {other:?}").into()),
    }

    match summary_b {
        RecoveryHydration::Summary(s) => {
            assert_eq!(s.terminal, Some(RecoveryTerminalState::Cancelled));
        }
        RecoveryHydration::FrameSeed(_) => {
            return Err("expected Summary".into());
        }
        other => return Err(format!("expected Summary, got {other:?}").into()),
    }
    Ok(())
}
