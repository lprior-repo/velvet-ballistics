#![forbid(unsafe_code)]

use proptest::prelude::*;
use vb_core::{ActionId, RunId, SlotIdx, StepIdx};
use vb_storage::recovery::hydrate::{
    hydrate_dimensions_positive, hydrate_events_preconditions,
    hydrate_snapshot_tail_seq_after_snapshot,
};
use vb_storage::recovery::replay::core::{
    replay_attempt_is_current, replay_attempt_is_stale, replay_step_order_diverges,
};
use vb_storage::recovery::{
    ActionReplayTracker, RunSnapshot, UnsupportedRecoveryState,
    recover_raw_runtime_frame_seed_from_events,
};
use vb_storage::{EventSeq, JournalEvent};

fn unsupported_flags() -> impl Strategy<Value = UnsupportedRecoveryState> {
    (any::<bool>(), any::<bool>(), any::<bool>(), any::<bool>()).prop_map(
        |(slot_values, slot_taint, action_payloads, pending_actions)| UnsupportedRecoveryState {
            slot_values,
            slot_taint,
            action_payloads,
            pending_actions,
        },
    )
}

proptest! {
    #[test]
    fn proptest_unsupported_recovery_state_union(left in unsupported_flags(), right in unsupported_flags()) {
        let union = left.union(right);
        prop_assert!(UnsupportedRecoveryState::SUPPORTED.is_fully_supported());
        prop_assert_eq!(union.slot_values, left.slot_values || right.slot_values);
        prop_assert_eq!(union.slot_taint, left.slot_taint || right.slot_taint);
        prop_assert_eq!(union.action_payloads, left.action_payloads || right.action_payloads);
        prop_assert_eq!(union.pending_actions, left.pending_actions || right.pending_actions);
    }

    #[test]
    fn proptest_seed_dimensions(max_index in prop_oneof![Just(None), any::<u16>().prop_map(Some)]) {
        let run = RunId::new(7);
        let mut events = vec![JournalEvent::RunAccepted {
            run,
            seq: EventSeq::new(0),
            workflow: vb_core::WorkflowDigest::from_bytes([1; 32]),
        }];
        events.extend(max_index.map(|step| JournalEvent::StepStarted {
            run,
            seq: EventSeq::new(1),
            step: StepIdx::new(step),
            attempt: 1,
        }));
        let result = recover_raw_runtime_frame_seed_from_events(&events).map(|seed| seed.step_count);
        match (max_index, result) {
            (None, Ok(count)) => prop_assert_eq!(count, 0),
            (Some(u16::MAX), Err(_)) => {}
            (Some(index), Ok(count)) => prop_assert_eq!(Some(count), index.checked_add(1)),
            other => prop_assert!(false, "unexpected dimension result: {other:?}"),
        }
    }

    #[test]
    fn proptest_action_replay_tracker_monotonic(action in any::<u16>(), step in any::<u16>()) {
        let action = ActionId::new(action);
        let step = StepIdx::new(step);
        let mut completed = ActionReplayTracker::new();
        completed.mark_completed(action, step);
        prop_assert!(completed.has_completed(action, step));
        prop_assert!(completed.is_resolved(action, step));

        let mut failed = ActionReplayTracker::new();
        failed.mark_failed(action, step);
        prop_assert!(failed.has_failed(action, step));
        prop_assert!(failed.is_resolved(action, step));
    }

    #[test]
    fn proptest_hydrate_run_frame_preconditions(snapshot_seq in 0_u64..1_000, tail_delta in 1_u64..1_000) {
        let snapshot = RunSnapshot {
            run: RunId::new(1),
            seq: EventSeq::new(snapshot_seq),
            workflow: vb_core::WorkflowDigest::from_bytes([1; 32]),
            slots: vec![1],
            taint: vec![],
        };
        let tail = vec![JournalEvent::RunFinished {
            run: RunId::new(1),
            seq: EventSeq::new(snapshot_seq.saturating_add(tail_delta)),
            result: SlotIdx::new(0),
            attempt: 1,
        }];
        prop_assert!(hydrate_snapshot_tail_seq_after_snapshot(&snapshot, &tail));
        prop_assert!(hydrate_dimensions_positive(1, 1));
    }

    #[test]
    fn proptest_hydrate_run_frame_from_events_preconditions(non_empty in any::<bool>()) {
        let events = if non_empty {
            vec![JournalEvent::RunFailedEvent { run: RunId::new(1), seq: EventSeq::new(1), attempt: 1 }]
        } else {
            Vec::new()
        };
        prop_assert_eq!(hydrate_events_preconditions(&events), non_empty);
    }

    #[test]
    fn proptest_replay_events_attempt_filter(attempt in prop_oneof![Just(None), any::<u16>().prop_map(Some)], max_attempt in any::<u16>(), previous in prop_oneof![Just(None), any::<u16>().prop_map(|v| Some(StepIdx::new(v)))], current in any::<u16>()) {
        let observed = attempt.unwrap_or(1);
        prop_assert_eq!(replay_attempt_is_current(attempt, max_attempt), observed >= max_attempt);
        prop_assert_eq!(replay_attempt_is_stale(attempt, max_attempt), observed < max_attempt);
        prop_assert_eq!(replay_step_order_diverges(previous, StepIdx::new(current)), previous.is_some_and(|step| current < step.get()));
    }
}
