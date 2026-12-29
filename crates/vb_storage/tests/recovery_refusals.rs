#![forbid(unsafe_code)]

use vb_core::{ActionId, RunId, StepIdx, WorkflowDigest};
use vb_storage::recovery::{
    ActionReplayTracker, RecoveryError, hydrate_run_frame, hydrate_run_frame_from_events,
};
use vb_storage::{EventSeq, JournalEvent, RunSnapshot};

#[test]
fn ownership_precedes_missing_evidence() {
    for (stored, requested) in [(1, u64::MAX), (u64::MAX, 1)] {
        let run = RunId::new(requested);
        let mut snapshot = RunSnapshot {
            run: RunId::new(stored),
            seq: EventSeq::new(1),
            workflow: WorkflowDigest::from_bytes([1; 32]),
            slots: vec![],
            taint: vec![],
        };
        let tail = [JournalEvent::StepStarted {
            run,
            seq: EventSeq::new(2),
            step: StepIdx::ZERO,
            attempt: 1,
        }];
        for events in [&tail[..], &[]] {
            assert!(matches!(hydrate_run_frame(&snapshot, events, run),
                Err(RecoveryError::CorruptSnapshot { run: actual, seq }) if actual == run && seq == snapshot.seq));
        }
        snapshot.run = run;
        assert!(matches!(hydrate_run_frame(&snapshot, &[], run),
            Err(RecoveryError::NoRecoveryData { run: actual }) if actual == run));
        assert!(matches!(hydrate_run_frame_from_events(&[], run),
            Err(RecoveryError::NoRecoveryData { run: actual }) if actual == run));
    }
}

#[test]
fn terminal_action_marks_resolve_only_the_matching_pair() {
    for failed in [false, true] {
        for (action, step) in [(0, u16::MAX), (u16::MAX, 0), (7, 8)] {
            let mut tracker = ActionReplayTracker::new();
            let id = ActionId::new(action);
            let index = StepIdx::new(step);
            assert!(!tracker.is_resolved(id, index));
            for _ in 0..2 {
                if failed {
                    tracker.mark_failed(id, index);
                } else {
                    tracker.mark_completed(id, index);
                }
                assert!(tracker.is_resolved(id, index));
                assert_eq!(tracker.has_completed(id, index), !failed);
                assert!(!tracker.is_resolved(ActionId::new(action ^ 1), index));
                assert!(!tracker.is_resolved(id, StepIdx::new(step ^ 1)));
            }
        }
    }
}
