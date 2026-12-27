#![forbid(unsafe_code)]
#![cfg(kani)]

use crate::RuntimeError;
use crate::shard::resume_decision::{ResumeDecision, resume_decision};
use crate::shard::types::{RunAggregate, RunState, RuntimeEvent, RuntimeState};
use indexmap::IndexMap;
use kani_support::fixed_random_state;
use std::mem::ManuallyDrop;
use vb_core::ids::RunId;

// These are the state predicates passed by Shard::handle_resume after its
// existence and gate checks. Retry ownership and live boundaries are independent.
fn decision(state: RuntimeState, retry_owned: bool, live: bool) -> ResumeDecision {
    resume_decision(
        state == RuntimeState::Running,
        state == RuntimeState::Resumable,
        retry_owned,
        live,
    )
}

#[kani::proof]
fn kani_resume_initial_guard() {
    assert_eq!(
        decision(RuntimeState::Initial, kani::any(), kani::any()),
        ResumeDecision::NotResumable
    );
}

#[kani::proof]
fn kani_resume_resuming_guard() {
    assert_eq!(
        decision(RuntimeState::Resuming, kani::any(), kani::any()),
        ResumeDecision::NotResumable
    );
}

#[kani::proof]
fn kani_resume_already_running() {
    assert_eq!(
        decision(RuntimeState::Running, kani::any(), kani::any()),
        ResumeDecision::AlreadyRunning
    );
}

#[kani::proof]
fn kani_resume_append_before_drive() {
    let retry_owned: bool = kani::any();
    let live: bool = kani::any();
    let action = decision(RuntimeState::Resumable, retry_owned, live);
    match (retry_owned, live) {
        (true, _) => assert_eq!(action, ResumeDecision::NotResumable),
        (false, true) => assert_eq!(action, ResumeDecision::AlreadySuspended),
        (false, false) => assert_eq!(action, ResumeDecision::Drive),
    }
    assert_eq!(RuntimeEvent::Resume.target(), Some(RuntimeState::Resuming));
}

#[kani::proof]
fn kani_resume_append_failure_rollback() {
    assert_eq!(
        RuntimeEvent::ResumeRollback.target(),
        Some(RuntimeState::Resumable)
    );
    assert!(!RuntimeEvent::ResumeRollback.is_terminal());
}

#[kani::proof]
fn kani_resume_drive_failure_preserves_journal() {
    // This transition describes the state after failure. It does not model I/O.
    let Some(state) = RuntimeEvent::ResumeRollback.target() else {
        panic!("rollback cannot remove the run");
    };
    assert_eq!(state, RuntimeState::Resumable);
    assert_eq!(decision(state, false, false), ResumeDecision::Drive);
}

#[kani::proof]
fn kani_resume_rollback_consistency() {
    let event = match kani::any::<u8>() {
        0 => RuntimeEvent::Submit,
        1 => RuntimeEvent::Resume,
        2 => RuntimeEvent::ResumeRollback,
        3 => RuntimeEvent::DriveContinue,
        4 => RuntimeEvent::DriveFinished,
        5 => RuntimeEvent::AwaitAction,
        6 => RuntimeEvent::AwaitTimer,
        7 => RuntimeEvent::Fail,
        _ => RuntimeEvent::TerminalRemove,
    };
    let resumes = matches!(
        event,
        RuntimeEvent::AwaitAction | RuntimeEvent::AwaitTimer | RuntimeEvent::ResumeRollback
    );
    assert_eq!(event.is_resumable(), resumes);
    assert_eq!(event.target() == Some(RuntimeState::Resumable), resumes);
    assert_eq!(
        event.is_terminal(),
        matches!(
            event,
            RuntimeEvent::DriveFinished | RuntimeEvent::Fail | RuntimeEvent::TerminalRemove
        )
    );
}

#[kani::proof]
fn kani_resume_apply_state_transitions() {
    // Shard::apply delegates every transition to RuntimeEvent::target.
    use RuntimeEvent::*;
    use RuntimeState::*;
    assert_eq!(Submit.target(), Some(Initial));
    assert_eq!(Resume.target(), Some(Resuming));
    assert_eq!(ResumeRollback.target(), Some(Resumable));
    assert_eq!(DriveContinue.target(), Some(Running));
    assert_eq!(AwaitAction.target(), Some(Resumable));
    assert_eq!(AwaitTimer.target(), Some(Resumable));
    assert_eq!(Fail.target(), None);
    assert_eq!(TerminalRemove.target(), None);
    assert_eq!(DriveFinished.target(), None);
}

// Kani #5101: fixed keys do not establish iteration-order independence.
#[kani::proof]
#[kani::stub(std::hash::RandomState::new, fixed_random_state)]
// Each index has at most one key. Kani models hashbrown’s SIMD
// control group with a loop over 16 lanes plus an exit check.
// Retain the indexes and results to exclude recursive state and error drops.
#[kani::unwind(17)]
fn kani_terminal_membership_cannot_coexist_with_runtime_state() {
    let mut aggregate = ManuallyDrop::new(RunAggregate::new());
    let run = RunId::new(kani::any());
    let runs = ManuallyDrop::new(IndexMap::<RunId, RunState>::new());
    assert!(ManuallyDrop::new(aggregate.checked_out_insert(run, 1)).is_ok());
    assert!(
        ManuallyDrop::new(aggregate.runtime_state_insert(&runs, run, RuntimeState::Running, 1))
            .is_ok()
    );
    assert_eq!(
        aggregate.runtime_state_get(run),
        Some(RuntimeState::Running)
    );
    assert!(matches!(
        &*ManuallyDrop::new(aggregate.terminal_insert(&runs, run, 1)),
        Ok(true)
    ));
    assert!(aggregate.terminal_contains(run));
    assert!(aggregate.runtime_state_get(run).is_none());
    assert!(matches!(
        &*ManuallyDrop::new(aggregate.runtime_state_insert(&runs, run, RuntimeState::Resumable, 1)),
        Err(RuntimeError::RunAlreadyExists)
    ));
    assert!(aggregate.runtime_state_get(run).is_none());
}

// Kani #5101: fixed keys do not establish iteration-order independence.
#[kani::proof]
#[kani::stub(std::hash::RandomState::new, fixed_random_state)]
// Each index has at most one key. Kani models hashbrown’s SIMD
// control group with a loop over 16 lanes plus an exit check.
// Retain the indexes and results to exclude recursive state and error drops.
// memcmp can compare all 35 bytes of "runtime_state_failed_terminal_split" plus its exit guard.
#[kani::unwind(36)]
fn kani_failed_runtime_state_insert_rejected() {
    let mut aggregate = ManuallyDrop::new(RunAggregate::new());
    let run = RunId::new(kani::any());
    let runs = ManuallyDrop::new(IndexMap::<RunId, RunState>::new());
    assert!(ManuallyDrop::new(aggregate.checked_out_insert(run, 1)).is_ok());
    assert!(matches!(
        &*ManuallyDrop::new(aggregate.runtime_state_insert(&runs, run, RuntimeState::Failed, 1)),
        Err(RuntimeError::UnsupportedOperation {
            operation: "runtime_state_failed_terminal_split"
        })
    ));
    assert!(aggregate.runtime_state_get(run).is_none());
}
