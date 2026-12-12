#![forbid(unsafe_code)]

use proptest::prelude::*;
use vb_core::{RunId, WorkflowDigest};
use vb_storage::recovery::replay::core::recover_snapshot_plus_tail;
use vb_storage::recovery::types::ActionReplayTracker;
use vb_storage::{EventSeq, JournalEvent};

fn make_snapshot(run: RunId, seq: u64) -> vb_storage::recovery::types::RunSnapshot {
    vb_storage::recovery::types::RunSnapshot {
        run,
        seq: EventSeq::new(seq),
        workflow: WorkflowDigest::from_bytes([0x42; 32]),
        slots: Vec::new(),
        taint: Vec::new(),
    }
}

fn make_run_accepted(run: RunId, seq: u64) -> JournalEvent {
    JournalEvent::RunAccepted {
        run,
        seq: EventSeq::new(seq),
        workflow: WorkflowDigest::from_bytes([0x42; 32]),
    }
}

fn make_step_started(run: RunId, seq: u64, step: vb_core::StepIdx) -> JournalEvent {
    JournalEvent::StepStarted {
        run,
        seq: EventSeq::new(seq),
        step,
        attempt: 1,
    }
}

proptest! {
    #[test]
    fn prop_single_tail_event_replay(
        snapshot_seq in 0u64..1000u64,
    ) {
        let run = RunId::new(1);
        let snapshot = make_snapshot(run, snapshot_seq);

        let tail_seq = snapshot_seq.checked_add(1).unwrap_or(snapshot_seq);
        let tail_event = make_run_accepted(run, tail_seq);
        let tail_events = vec![tail_event];

        let mut tracker = ActionReplayTracker::new();
        let result = recover_snapshot_plus_tail(&snapshot, &tail_events, &mut tracker, &[]);

        let replayed = result.map_err(|error| {
            proptest::test_runner::TestCaseError::fail(format!(
                "recover_snapshot_plus_tail should succeed for valid tail at seq+1: {error:?}"
            ))
        })?;
        prop_assert!(replayed.len() == 1, "exactly one event should be replayed, got {}", replayed.len());
        let first = replayed.first().ok_or_else(|| {
            proptest::test_runner::TestCaseError::fail("expected one replayed event")
        })?;
        prop_assert!(first.seq() == EventSeq::new(tail_seq),
            "replayed event seq should be {}, got {}", tail_seq, first.seq().get());
    }
}

proptest! {
    #[test]
    fn prop_single_step_started_tail_replay(
        snapshot_seq in 0u64..500u64,
        step in 0u16..10u16,
    ) {
        let run = RunId::new(1);
        let snapshot = make_snapshot(run, snapshot_seq);

        let tail_seq = snapshot_seq.checked_add(1).unwrap_or(snapshot_seq);
        let tail_event = make_step_started(run, tail_seq, vb_core::StepIdx::new(step));
        let tail_events = vec![tail_event];

        let mut tracker = ActionReplayTracker::new();
        let result = recover_snapshot_plus_tail(&snapshot, &tail_events, &mut tracker, &[]);

        let replayed = result.map_err(|error| {
            proptest::test_runner::TestCaseError::fail(format!(
                "StepStarted tail at seq+1 should replay successfully: {error:?}"
            ))
        })?;
        prop_assert!(replayed.len() == 1, "StepStarted tail should be replayed as single event");
    }
}

proptest! {
    #[test]
    fn prop_overlapping_tail_returns_divergence(
        snapshot_seq in 1u64..500u64,
        tail_seq in 0u64..500u64,
    ) {
        let overlap_seq = tail_seq.checked_rem(snapshot_seq.saturating_add(1)).unwrap_or(0);

        let run = RunId::new(1);
        let snapshot = make_snapshot(run, snapshot_seq);
        let tail_event = make_run_accepted(run, overlap_seq);
        let tail_events = vec![tail_event];

        let mut tracker = ActionReplayTracker::new();
        let result = recover_snapshot_plus_tail(&snapshot, &tail_events, &mut tracker, &[]);

        if overlap_seq <= snapshot_seq {
            prop_assert!(result.is_err(), "overlapping tail should return Err");
        }
    }
}

proptest! {
    #[test]
    fn prop_empty_tail_is_valid_for_any_snapshot(
        snapshot_seq in 0u64..100u64,
    ) {
        let run = RunId::new(1);
        let snapshot = make_snapshot(run, snapshot_seq);
        let tail_events: Vec<JournalEvent> = Vec::new();

        let mut tracker = ActionReplayTracker::new();
        let result = recover_snapshot_plus_tail(&snapshot, &tail_events, &mut tracker, &[]);

        let replayed = result.map_err(|error| {
            proptest::test_runner::TestCaseError::fail(format!(
                "empty tail should always be valid: seq={snapshot_seq}, error={error:?}"
            ))
        })?;
        prop_assert!(replayed.is_empty(), "empty tail should replay to empty vec");
    }
}

proptest! {
    #[test]
    fn prop_snapshot_seq_in_valid_range(
        snapshot_seq in 0u64..u64::MAX,
    ) {
        let run = RunId::new(1);
        let snapshot = make_snapshot(run, snapshot_seq);

        prop_assert_eq!(snapshot.seq.get(), snapshot_seq);
        prop_assert!(snapshot.seq.get() < u64::MAX, "generated snapshot seq must stay below overflow sentinel");

        if snapshot.seq.get() == u64::MAX {
        }
    }
}
