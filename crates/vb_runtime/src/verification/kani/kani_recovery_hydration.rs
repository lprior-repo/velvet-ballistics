#![cfg(kani)]
#![forbid(unsafe_code)]

use kani_support::fixed_random_state;
use std::mem::ManuallyDrop;

// Retain the recovered results through each proof. The alternatives in
// RecoveryError include recursive storage errors, whose destructors are
// unrelated to digest comparison and recovery-input validation.
use vb_core::{ActionId, RunId, StepIdx, WorkflowDigest};
use vb_storage::recovery::{
    ActionReplayTracker, RecoveryError, RecoveryHydration, RecoveryRuntimeSummary, RunSnapshot,
    hydrate_run_frame, hydrate_run_frame_from_events,
};
use vb_storage::{EventSeq, JournalEvent};

#[kani::proof]
fn verify_summary_recovery_deterministic_on_same_input() {
    let run_id: u64 = kani::any();

    let summary = RecoveryRuntimeSummary {
        run: RunId::new(run_id),
        first_seq: EventSeq::new(0),
        last_seq: EventSeq::new(3),
        workflow: Some(WorkflowDigest::from_bytes([1u8; 32])),
        steps_started: 1,
        steps_succeeded: 1,
        actions_scheduled: 0,
        actions_resolved: 0,
        suspensions: 0,
        slots_written: 0,
        terminal: None,
    };

    let a = RecoveryHydration::Summary(summary).summary();
    let b = RecoveryHydration::Summary(summary).summary();
    assert_eq!(a, b);
    assert_eq!(a, summary);

    let summary_run = a.run;
    assert!(summary_run.get() == run_id);
}

// Kani #5101: fixed hash keys. No assertion depends on map iteration order.
#[kani::proof]
#[kani::stub(std::hash::RandomState::new, fixed_random_state)]
fn verify_empty_events_returns_no_recovery_data() {
    let requested = RunId::new(kani::any());
    let result = ManuallyDrop::new(hydrate_run_frame_from_events(&[], requested));
    match &*result {
        Err(RecoveryError::NoRecoveryData { run }) if *run == requested => {}
        _ => panic!("expected NoRecoveryData"),
    }
}

#[kani::proof]
fn verify_check_compiled_ir_digest_rejects_any_mismatch() {
    let expected = WorkflowDigest::from_bytes(kani::any());
    let found = WorkflowDigest::from_bytes(kani::any());
    if expected == found {
        return;
    }

    let result = ManuallyDrop::new(vb_storage::recovery::check_compiled_ir_digest(
        expected, found,
    ));
    let Err(RecoveryError::CompiledIrDigestMismatch {
        expected: err_expected,
        found: err_found,
    }) = &*result
    else {
        panic!("expected mismatch error");
    };
    assert!(*err_expected == expected);
    assert!(*err_found == found);
}

#[kani::proof]
fn verify_check_compiled_ir_digest_accepts_exact_match() {
    let digest = WorkflowDigest::from_bytes(kani::any());

    let result = ManuallyDrop::new(vb_storage::recovery::check_compiled_ir_digest(
        digest, digest,
    ));
    match &*result {
        Ok(()) => {}
        Err(_) => panic!("identical digests must pass"),
    }
}

// Kani #5101 affects the replay maps. Fixed keys prove no iteration order.
#[kani::proof]
#[kani::stub(std::hash::RandomState::new, fixed_random_state)]
fn verify_action_replay_tracker_new_has_nothing_resolved() {
    let tracker = ActionReplayTracker::new();
    let action_id: u16 = kani::any();
    let step_idx: u16 = kani::any();

    let resolved = tracker.is_resolved(ActionId::new(action_id), StepIdx::new(step_idx));
    assert!(!resolved);
}

// Kani #5101 affects the replay maps. Fixed keys prove no iteration order.
#[kani::proof]
#[kani::stub(std::hash::RandomState::new, fixed_random_state)]
// One key in a fresh four-bucket table fits a single control group.
// Kani models the SIMD bitmask with 16 lanes plus an exit guard.
#[kani::unwind(17)]
fn verify_action_replay_tracker_is_resolved_after_mark_completed() {
    let action_id: u16 = kani::any();
    let step_idx: u16 = kani::any();

    let mut tracker = ActionReplayTracker::new();
    tracker.mark_completed(ActionId::new(action_id), StepIdx::new(step_idx));

    let resolved = tracker.is_resolved(ActionId::new(action_id), StepIdx::new(step_idx));
    assert!(resolved);
}

// Kani #5101 affects the replay maps. Fixed keys prove no iteration order.
#[kani::proof]
#[kani::stub(std::hash::RandomState::new, fixed_random_state)]
// One key in a fresh four-bucket table fits a single control group.
// Kani models the SIMD bitmask with 16 lanes plus an exit guard.
#[kani::unwind(17)]
fn verify_action_replay_tracker_mark_failed_marks_resolved() {
    let action_id: u16 = kani::any();
    let step_idx: u16 = kani::any();

    let mut tracker = ActionReplayTracker::new();
    tracker.mark_failed(ActionId::new(action_id), StepIdx::new(step_idx));

    let resolved = tracker.is_resolved(ActionId::new(action_id), StepIdx::new(step_idx));
    assert!(resolved);
}

// Kani #5101: fixed hash keys. No assertion depends on map iteration order.
#[kani::proof]
#[kani::stub(std::hash::RandomState::new, fixed_random_state)]
fn verify_corrupt_snapshot_with_mismatched_run_is_rejected() {
    let wrong_run_id: u64 = kani::any();
    let correct_run_id: u64 = kani::any();
    if wrong_run_id == correct_run_id {
        return;
    }

    let snapshot = RunSnapshot {
        run: RunId::new(wrong_run_id),
        seq: EventSeq::new(1),
        workflow: WorkflowDigest::from_bytes([1u8; 32]),
        slots: vec![],
        taint: vec![],
    };

    let tail = vec![JournalEvent::StepStarted {
        run: RunId::new(correct_run_id),
        seq: EventSeq::new(2),
        step: StepIdx::ZERO,
        attempt: 1,
    }];

    let result = ManuallyDrop::new(hydrate_run_frame(
        &snapshot,
        &tail,
        RunId::new(correct_run_id),
    ));
    assert!(result.is_err());
}

// Kani #5101: fixed hash keys. No assertion depends on map iteration order.
#[kani::proof]
#[kani::stub(std::hash::RandomState::new, fixed_random_state)]
fn verify_empty_snapshot_and_tail_rejected() {
    let snapshot = RunSnapshot {
        run: RunId::new(1),
        seq: EventSeq::new(0),
        workflow: WorkflowDigest::from_bytes([0u8; 32]),
        slots: vec![],
        taint: vec![],
    };

    let result = ManuallyDrop::new(hydrate_run_frame(&snapshot, &[], RunId::new(1)));
    assert!(result.is_err());
}

// The integration test ownership_precedes_missing_evidence also exercises
// the public hydration API and the conversion to RecoveryError.
#[kani::proof]
fn snapshot_owner_exact_violation() {
    let stored = RunId::new(kani::any());
    let requested = RunId::new(kani::any());
    let seq = EventSeq::new(kani::any());
    let result = vb_storage::snapshot_checks::owner(stored, seq, requested);
    if stored == requested {
        assert!(result.is_ok());
    } else {
        assert!(result == Err(Some((requested, stored, seq))));
    }
    kani::cover!(stored == requested, "matching snapshot");
    kani::cover!(stored != requested, "another owner");
}

#[kani::proof]
fn snapshot_missing_evidence_exact_violation() {
    let requested = RunId::new(kani::any());
    let (tail, slots, taint): (bool, bool, bool) = kani::any();
    let result = vb_storage::snapshot_checks::evidence(!tail, !slots, !taint, requested);
    if tail || slots || taint {
        assert!(result.is_ok());
    } else {
        assert!(result == Err(Some(requested)));
    }
    kani::cover!(result.is_ok(), "some recovery evidence");
    kani::cover!(result.is_err(), "nothing to recover");
}
