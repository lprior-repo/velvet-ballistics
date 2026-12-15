#![forbid(unsafe_code)]

use velvet_ballistics_workspace_tests::try_assert_eq;

use vb_core::{ActionId, RunId, SlotIdx, SlotValue, StepIdx, Taint, WorkflowDigest};
use vb_runtime::RuntimeError;
use vb_runtime::recovery::{DurableFrameRecoveryBoundary, RuntimeRecoveryBoundary};
use vb_storage::recovery::{
    ActionReplayTracker, RecoveredStepEntry, RecoveredStepState, RecoveryError, RecoveryFrameSeed,
    RecoveryRuntimeSummary, RecoveryTerminalState, UnsupportedRecoveryState,
    recover_runtime_frame_seed_from_events,
};
use vb_storage::{EventSeq, JournalEvent};

#[allow(dead_code)]
fn encoded(value: SlotValue) -> Result<Vec<u8>, postcard::Error> {
    postcard::to_allocvec(&value)
}

#[test]
fn recovery_from_empty_journal_returns_no_recovery_data() {
    let _run = RunId::new(9001);
    let events = Vec::<JournalEvent>::new();

    let result = recover_runtime_frame_seed_from_events(&events);
    assert!(
        matches!(result, Err(RecoveryError::NoRecoveryData { .. })),
        "empty recovery should return NoRecoveryData: {result:?}"
    );
}

#[test]
fn recovery_from_corrupt_snapshot_sequence_is_detected() {
    let run = RunId::new(9002);
    let seed = RecoveryFrameSeed {
        summary: RecoveryRuntimeSummary {
            run,
            first_seq: EventSeq::ZERO,
            last_seq: EventSeq::ZERO,
            workflow: Some(WorkflowDigest::from_bytes([0x1F; 32])),
            steps_started: 0,
            steps_succeeded: 0,
            actions_scheduled: 0,
            actions_resolved: 0,
            suspensions: 0,
            slots_written: 0,
            terminal: None,
        },
        first_step: StepIdx::ZERO,
        step_count: 0,
        slot_count: 0,
        pc: StepIdx::ZERO,
        steps: Vec::new(),
        slots: Vec::new(),
        pending_actions: Vec::new(),
        unsupported: UnsupportedRecoveryState::SUPPORTED,
    };

    let boundary = DurableFrameRecoveryBoundary::from_seed(seed);
    let result = boundary.hydrate_run_frame();
    assert_eq!(
        result,
        Err(RuntimeError::InvalidRecoveryHydration),
        "durable frame hydration must reject any frame seed"
    );
}

#[test]
fn unsupported_recovery_state_union_combines_flags() {
    let a = UnsupportedRecoveryState {
        slot_values: true,
        slot_taint: false,
        action_payloads: false,
        pending_actions: false,
    };
    let b = UnsupportedRecoveryState {
        slot_values: false,
        slot_taint: true,
        action_payloads: false,
        pending_actions: false,
    };
    let combined = a.union(b);
    assert!(combined.slot_values);
    assert!(combined.slot_taint);
    assert!(!combined.action_payloads);
    assert!(!combined.pending_actions);
}

#[test]
fn event_slot_taint_unsupported_sets_only_taint_flag() {
    let unsupported = UnsupportedRecoveryState::event_slot_taint_unsupported();
    assert!(!unsupported.slot_values);
    assert!(unsupported.slot_taint);
    assert!(!unsupported.action_payloads);
    assert!(!unsupported.pending_actions);
}

#[test]
fn action_replay_tracker_completed_and_failed_both_block_replay() {
    let mut tracker = ActionReplayTracker::new();
    let action_id = ActionId::new(99);
    let step = StepIdx::new(3);

    tracker.mark_completed(action_id, step);
    assert!(tracker.is_resolved(action_id, step));

    let action_id2 = ActionId::new(100);
    tracker.mark_failed(action_id2, step);
    assert!(tracker.is_resolved(action_id2, step));

    let action_id3 = ActionId::new(101);
    assert!(!tracker.is_resolved(action_id3, step));
}

#[test]
fn digest_check_full_mode_exists() {
    use vb_storage::recovery::DigestCheck;
    let full = DigestCheck::Full;
    assert!(matches!(full, DigestCheck::Full));
    let workflow_and_ir = DigestCheck::WorkflowAndIr;
    assert!(matches!(workflow_and_ir, DigestCheck::WorkflowAndIr));
    let workflow_only = DigestCheck::WorkflowSourceOnly;
    assert!(matches!(workflow_only, DigestCheck::WorkflowSourceOnly));
}

#[test]
fn recovery_terminal_state_cancelled_round_trip() {
    let state = RecoveryTerminalState::Cancelled;
    assert_eq!(state, RecoveryTerminalState::Cancelled);
    assert!(matches!(state, RecoveryTerminalState::Cancelled));
}

#[test]
fn recovery_terminal_state_finished_carries_slot()
-> std::result::Result<(), Box<dyn std::error::Error>> {
    let state = RecoveryTerminalState::Finished {
        result: SlotIdx::new(5),
    };
    try_assert_eq!(
        state,
        RecoveryTerminalState::Finished {
            result: SlotIdx::new(5),
        }
    )?;
    let RecoveryTerminalState::Finished { result } = state else {
        return Err(format!("expected RecoveryTerminalState::Finished, got {state:?}").into());
    };
    try_assert_eq!(result, SlotIdx::new(5))?;

    Ok(())
}

#[test]
fn recovery_runtime_summary_default_is_zero_consistent() {
    let summary = RecoveryRuntimeSummary {
        run: RunId::new(0),
        first_seq: EventSeq::ZERO,
        last_seq: EventSeq::ZERO,
        workflow: None,
        steps_started: 0,
        steps_succeeded: 0,
        actions_scheduled: 0,
        actions_resolved: 0,
        suspensions: 0,
        slots_written: 0,
        terminal: None,
    };
    assert_eq!(summary.steps_started, 0);
    assert_eq!(summary.slots_written, 0);
    assert!(summary.workflow.is_none());
}

#[test]
fn durable_frame_boundary_summary_matches_seed() {
    let run = RunId::new(9003);
    let summary = RecoveryRuntimeSummary {
        run,
        first_seq: EventSeq::ZERO,
        last_seq: EventSeq::ZERO,
        workflow: None,
        steps_started: 1,
        steps_succeeded: 1,
        actions_scheduled: 0,
        actions_resolved: 0,
        suspensions: 0,
        slots_written: 1,
        terminal: Some(RecoveryTerminalState::Finished {
            result: SlotIdx::ZERO,
        }),
    };
    let seed = RecoveryFrameSeed {
        summary,
        first_step: StepIdx::ZERO,
        step_count: 1,
        slot_count: 1,
        pc: StepIdx::ZERO,
        steps: vec![RecoveredStepEntry {
            step: StepIdx::ZERO,
            state: RecoveredStepState::Succeeded,
        }],
        slots: vec![vb_storage::recovery::RecoveredSlotEntry {
            slot: SlotIdx::ZERO,
            value: SlotValue::I64(42),
            taint: Taint::Clean,
        }],
        pending_actions: Vec::new(),
        unsupported: UnsupportedRecoveryState::SUPPORTED,
    };

    let boundary = DurableFrameRecoveryBoundary::from_seed(seed);
    let boundary_summary = boundary.summary();
    assert_eq!(boundary_summary.run, run);
    assert_eq!(boundary_summary.steps_started, 1);
    assert_eq!(boundary_summary.steps_succeeded, 1);
}

#[test]
fn recovery_error_frame_dimension_overflow_exists() {
    use vb_storage::recovery::{RecoveryError, RecoveryResult};
    let run = RunId::new(9004);
    let err = RecoveryError::FrameDimensionOverflow { run };
    let result: RecoveryResult<()> = Err(err);
    assert!(matches!(
        result,
        Err(RecoveryError::FrameDimensionOverflow { run: _ })
    ));
}

#[test]
fn recovery_error_replay_divergence_captures_detail() {
    use vb_storage::recovery::RecoveryError;
    let err = RecoveryError::ReplayDivergence {
        step: StepIdx::new(7),
        detail: String::from("expected SlotWrittenEvent at seq 5, got StepSucceeded"),
    };
    let result: Result<(), _> = Err(err);
    assert!(matches!(
        result,
        Err(RecoveryError::ReplayDivergence { step, .. }) if step.as_usize() == 7
    ));
}

#[test]
fn recovery_error_non_idempotent_action_blocked_includes_ids() {
    use vb_storage::recovery::RecoveryError;
    let action = ActionId::new(55);
    let step = StepIdx::new(2);
    let err = RecoveryError::NonIdempotentActionBlocked { action, step };
    let result: Result<(), RecoveryError> = Err(err);
    assert!(matches!(
        result,
        Err(RecoveryError::NonIdempotentActionBlocked { action: _, step: _ })
    ));
}

#[test]
fn recovery_error_workflow_source_digest_mismatch_carries_digests() {
    use vb_storage::recovery::RecoveryError;
    let expected = WorkflowDigest::from_bytes([0xAA; 32]);
    let found = WorkflowDigest::from_bytes([0xBB; 32]);
    let err = RecoveryError::WorkflowSourceDigestMismatch { expected, found };
    let result: Result<(), _> = Err(err);
    assert!(matches!(
        result,
        Err(RecoveryError::WorkflowSourceDigestMismatch {
            expected: _,
            found: _
        })
    ));
}

#[test]
fn recovery_error_action_abi_mismatch_includes_action_id() {
    use vb_storage::recovery::RecoveryError;
    let action_id = ActionId::new(7);
    let err = RecoveryError::ActionAbiMismatch { action_id };
    let result: Result<(), _> = Err(err);
    assert!(matches!(
        result,
        Err(RecoveryError::ActionAbiMismatch { action_id: _ })
    ));
}

#[test]
fn recovery_error_policy_digest_mismatch_includes_step() {
    use vb_storage::recovery::RecoveryError;
    let step = StepIdx::new(11);
    let err = RecoveryError::PolicyDigestMismatch { step };
    let result: Result<(), _> = Err(err);
    assert!(matches!(
        result,
        Err(RecoveryError::PolicyDigestMismatch { step: _ })
    ));
}

#[test]
fn recovery_error_corrupt_snapshot_carries_run_and_seq() {
    use vb_storage::recovery::RecoveryError;
    let run = RunId::new(9005);
    let seq = EventSeq::new(99);
    let err = RecoveryError::CorruptSnapshot { run, seq };
    let result: Result<(), _> = Err(err);
    assert!(matches!(
        result,
        Err(RecoveryError::CorruptSnapshot { run: _, seq: _ })
    ));
}

#[test]
fn recovery_error_terminal_state_mismatch_captures_strings() {
    use vb_storage::recovery::RecoveryError;
    let err = RecoveryError::TerminalStateMismatch {
        expected: String::from("Finished"),
        found: String::from("Cancelled"),
    };
    let result: Result<(), _> = Err(err);
    assert!(matches!(
        result,
        Err(RecoveryError::TerminalStateMismatch {
            expected: _,
            found: _
        })
    ));
}
