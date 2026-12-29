use super::super::accounting::reject_resolved_action;
use super::{JournalEvent, RecoveryError, RunId, RunSnapshot, StepIdx, reject_if_cannot_resume};
use crate::EventSeq;
use crate::recovery::types::ActionReplayTracker;
use vb_core::{ActionId, WorkflowDigest};

#[test]
fn hydration_refusal_binds_resolution_to_the_exact_action_and_step() {
    let action = ActionId::new(17);
    let step = StepIdx::new(23);
    for record in [
        ActionReplayTracker::mark_completed,
        ActionReplayTracker::mark_failed,
    ] {
        let mut tracker = ActionReplayTracker::new();
        record(&mut tracker, action, StepIdx::new(24));
        record(&mut tracker, ActionId::new(18), step);
        assert_eq!(reject_resolved_action(&tracker, action, step), Ok(()));
        record(&mut tracker, action, step);
        assert_eq!(
            reject_resolved_action(&tracker, action, step),
            Err(RecoveryError::NonIdempotentActionBlocked { action, step })
        );
    }
}

#[test]
fn hydration_refusal_keeps_run_and_first_remaining_blocker() -> crate::test_assertions::TestResult {
    let run = RunId::new(71);
    let step = StepIdx::new(3);
    let action = ActionId::new(5);
    let snapshot = RunSnapshot {
        run,
        seq: EventSeq::ZERO,
        workflow: WorkflowDigest::from_bytes([7; 32]),
        slots: vec![],
        taint: vec![],
    };
    let tail = [
        JournalEvent::WaitScheduledEvent {
            run,
            seq: EventSeq::new(1),
            step,
            attempt: 1,
        },
        JournalEvent::ActionScheduled {
            run,
            seq: EventSeq::new(2),
            step,
            action,
            attempt: 1,
        },
        JournalEvent::ActionCompletedEvent {
            run,
            seq: EventSeq::new(3),
            step,
            action,
            attempt: 1,
        },
        JournalEvent::WaitResolvedEvent {
            run,
            seq: EventSeq::new(4),
            step,
            attempt: 1,
        },
    ];
    for (length, expected) in [
        (1, "pending_timers"),
        (2, "pending_actions"),
        (3, "pending_timers"),
    ] {
        check_assert_eq!(
            reject_if_cannot_resume(
                &snapshot,
                tail.get(..length).ok_or("missing refusal prefix")?,
                run
            ),
            Err(RecoveryError::UnsupportedFrameSeed {
                run,
                reason: expected.to_owned()
            })
        );
    }
    check_assert_eq!(reject_if_cannot_resume(&snapshot, &tail, run), Ok(()));
    Ok(())
}
