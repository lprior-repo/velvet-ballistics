use super::*;
use crate::EventSeq;
use crate::JournalEvent;
use vb_core::action::compute_action_idempotency_key;
use vb_core::ids::SeqNo;
use vb_core::{ActionId, ActionTicket, RunId, StepIdx};

#[path = "envelope_tests.rs"]
mod envelope_tests;

fn step_event(step: u16) -> JournalEvent {
    JournalEvent::StepStarted {
        run: RunId::new(1),
        seq: EventSeq::new(1),
        step: StepIdx::new(step),
        attempt: 1,
    }
}

fn action_completed(step: u16, action: u16) -> JournalEvent {
    JournalEvent::ActionCompletedEvent {
        run: RunId::new(1),
        seq: EventSeq::new(2),
        step: StepIdx::new(step),
        action: ActionId::new(action),
        attempt: 1,
    }
}

fn action_failed(step: u16, action: u16) -> JournalEvent {
    JournalEvent::ActionFailedEvent {
        run: RunId::new(1),
        seq: EventSeq::new(2),
        step: StepIdx::new(step),
        action: ActionId::new(action),
        attempt: 1,
    }
}

fn run_failed() -> JournalEvent {
    JournalEvent::RunFailedEvent {
        run: RunId::new(1),
        seq: EventSeq::new(10),
        attempt: 1,
    }
}

fn run_cancelled() -> JournalEvent {
    JournalEvent::RunCancelled {
        run: RunId::new(1),
        seq: EventSeq::new(10),
        attempt: 1,
        reason: None,
    }
}

#[test]
fn t_001_empty_events() {
    let analysis = analyze_incident_events(&[]);
    assert!(!analysis.failure_found);
    assert_eq!(analysis.failure_code, "");
    assert!(analysis.failed_at_step.is_none());
    assert!(analysis.side_effects.is_empty());
}

#[test]
fn t_002_run_failed_event() {
    let events = vec![step_event(1), run_failed()];
    let analysis = analyze_incident_events(&events);
    assert!(analysis.failure_found);
    assert_eq!(analysis.failure_code, "RunFailed");
    assert_eq!(analysis.failed_at_step, Some(1));
}

#[test]
fn t_003_run_cancelled() {
    let events = vec![step_event(1), step_event(2), run_cancelled()];
    let analysis = analyze_incident_events(&events);
    assert!(analysis.failure_found);
    assert_eq!(analysis.failure_code, "RunCancelled");
    assert_eq!(analysis.failed_at_step, Some(2));
}

#[test]
fn t_004_action_completed_side_effects() -> crate::test_assertions::TestResult {
    let events = vec![action_completed(1, 100)];
    let analysis = analyze_incident_events(&events);
    check_condition!(!analysis.failure_found);
    check_assert_eq!(analysis.side_effects.len(), 1);
    check_assert_eq!(
        analysis
            .side_effects
            .first()
            .ok_or("analysis.side_effects fixture index out of range")?
            .step,
        1
    );
    check_assert_eq!(
        analysis
            .side_effects
            .first()
            .ok_or("analysis.side_effects fixture index out of range")?
            .action,
        100
    );
    check_condition!(matches!(
        analysis
            .side_effects
            .first()
            .ok_or("analysis.side_effects fixture index out of range")?
            .certainty,
        SideEffectCertainty::Confirmed
    ));
    Ok(())
}

#[test]
fn t_005_action_failed_side_effects() -> crate::test_assertions::TestResult {
    let events = vec![action_failed(2, 200)];
    let analysis = analyze_incident_events(&events);
    check_condition!(!analysis.failure_found);
    check_assert_eq!(analysis.side_effects.len(), 1);
    check_condition!(matches!(
        analysis
            .side_effects
            .first()
            .ok_or("analysis.side_effects fixture index out of range")?
            .certainty,
        SideEffectCertainty::Failed
    ));
    Ok(())
}

#[test]
fn t_006_multiple_events() {
    let events = vec![
        step_event(1),
        action_completed(1, 10),
        action_failed(1, 20),
        step_event(2),
        action_completed(2, 30),
        run_failed(),
    ];
    let analysis = analyze_incident_events(&events);
    assert!(analysis.failure_found);
    assert_eq!(analysis.failure_code, "RunFailed");
    assert_eq!(analysis.failed_at_step, Some(2));
    assert_eq!(analysis.side_effects.len(), 3);
}

#[test]
fn t_007_multiple_step_started_tracking() {
    let events = vec![
        step_event(1),
        step_event(3),
        step_event(5),
        step_event(7),
        run_failed(),
    ];
    let analysis = analyze_incident_events(&events);
    assert!(analysis.failure_found);
    assert_eq!(analysis.failed_at_step, Some(7));
}

#[test]
fn t_008_mixed_events() {
    let events = vec![
        step_event(1),
        action_completed(1, 10),
        step_event(2),
        action_failed(2, 20),
        step_event(3),
        action_completed(3, 30),
        run_failed(),
    ];
    let analysis = analyze_incident_events(&events);
    assert!(analysis.failure_found);
    assert_eq!(analysis.failure_code, "RunFailed");
    assert_eq!(analysis.failed_at_step, Some(3));
    assert_eq!(analysis.side_effects.len(), 3);
}

#[test]
fn t_009_run_failed_1_hint() -> crate::test_assertions::TestResult {
    let hints = build_repair_hints("RunFailed", &[], None);
    check_assert_eq!(hints.len(), 1);
    check_assert_eq!(
        *hints.first().ok_or("hints fixture index out of range")?,
        "investigate step output and engine logs for the failed step"
    );
    Ok(())
}

#[test]
fn t_010_run_failed_3_hints() -> crate::test_assertions::TestResult {
    let side_effects = vec![SideEffect {
        step: 1,
        action: 0,
        certainty: SideEffectCertainty::Confirmed,
    }];
    let hints = build_repair_hints("RunFailed", &side_effects, Some(3));
    check_assert_eq!(hints.len(), 3);
    check_assert_eq!(
        *hints.first().ok_or("hints fixture index out of range")?,
        "investigate step output and engine logs for the failed step"
    );
    check_assert_eq!(
        *hints.get(1).ok_or("hints fixture index out of range")?,
        "review side effects that completed before failure for compensating actions"
    );
    check_assert_eq!(
        *hints.get(2).ok_or("hints fixture index out of range")?,
        "consider retry from step 3 using the retry command"
    );
    Ok(())
}

#[test]
fn t_011_run_cancelled_1_hint() -> crate::test_assertions::TestResult {
    let hints = build_repair_hints("RunCancelled", &[], None);
    check_assert_eq!(hints.len(), 1);
    check_assert_eq!(
        *hints.first().ok_or("hints fixture index out of range")?,
        "run was cancelled; check if cancellation was intentional"
    );
    Ok(())
}

#[test]
fn t_012_run_cancelled_2_hints() -> crate::test_assertions::TestResult {
    let side_effects = vec![SideEffect {
        step: 2,
        action: 0,
        certainty: SideEffectCertainty::Confirmed,
    }];
    let hints = build_repair_hints("RunCancelled", &side_effects, None);
    check_assert_eq!(hints.len(), 2);
    check_assert_eq!(
        *hints.first().ok_or("hints fixture index out of range")?,
        "run was cancelled; check if cancellation was intentional"
    );
    check_assert_eq!(
        *hints.get(1).ok_or("hints fixture index out of range")?,
        "review completed side effects for partial cleanup needs"
    );
    Ok(())
}

#[test]
fn killed_incident_distinguishes_confirmed_and_abandoned_effects() {
    let killed = JournalEvent::RunKilled {
        run: RunId::new(1),
        seq: EventSeq::new(5),
        attempt: 1,
    };
    let hints = build_repair_hints("RunKilled", &[], None);
    assert!(matches!(hints.as_slice(), [reason] if reason.contains("killed")));
    let analysis =
        analyze_incident_events(&[action_completed(1, 3), action_abandoned(2, 4), killed]);
    let hints = build_repair_hints(&analysis.failure_code, &analysis.side_effects, Some(2));
    assert!(matches!(hints.as_slice(), [unknown, reason, cleanup]
        if unknown.contains("external system") && reason.contains("killed")
            && cleanup.contains("completed side effects")));
    assert!(!hints.iter().any(|hint| hint.contains("consider retry")));
}

#[test]
fn t_013_unknown_failure_code() {
    let hints = build_repair_hints("UnknownError", &[], None);
    assert!(hints.is_empty());
}

fn action_abandoned(step: u16, action: u16) -> JournalEvent {
    let run = RunId::new(1);
    let seq = SeqNo::new(3);
    let action_id = ActionId::new(action);
    JournalEvent::ActionAbandoned {
        run,
        seq: EventSeq::new(4),
        ticket: ActionTicket {
            run,
            step: StepIdx::new(step),
            seq,
            action: action_id,
            run_attempt: 1,
            attempt: 1,
            idempotency_key: compute_action_idempotency_key(run, 1, seq, action_id),
            capacity: 2,
            fencing_token: 0,
        },
    }
}

#[test]
fn t_014_action_abandoned_keeps_ticket_identity() -> crate::test_assertions::TestResult {
    let events = [action_abandoned(5, 9), run_cancelled()];
    let analysis = analyze_incident_events(&events);
    check_condition!(analysis.failure_found);
    check_condition!(matches!(
        analysis.side_effects.as_slice(),
        [SideEffect {
            step: 5,
            action: 9,
            certainty: SideEffectCertainty::Unknown
        }]
    ));
    let hints = build_repair_hints("RunFailed", &analysis.side_effects, Some(5));
    check_condition!(hints.iter().any(|hint| hint.contains("external system")));
    check_condition!(
        !hints
            .iter()
            .any(|hint| hint.contains("completed") || hint.contains("consider retry"))
    );
    Ok(())
}

/// Regression: a run that failed and keeps a checkpoint for a retry was reported as
/// running, although nothing will ever move it again by itself.
#[test]
fn a_failed_run_with_a_retry_checkpoint_is_failed_until_it_is_retried() {
    let run = RunId::new(1);
    let checkpoint = JournalEvent::RetryCheckpoint {
        run,
        seq: EventSeq::new(11),
        attempt: 2,
        step: StepIdx::new(0),
        payload_digest: *blake3::hash(&[7]).as_bytes(),
        payload: vec![7],
    };
    let retried = JournalEvent::RunRetried {
        run,
        seq: EventSeq::new(12),
        timestamp: vb_core::UtcTimestamp::UNIX_EPOCH,
    };
    let mut events = vec![step_event(0), run_failed(), checkpoint];
    let state = derive_lifecycle_state_from_events(&events);
    assert_eq!(state, LifecycleState::Failed);
    assert_eq!(lifecycle_state_to_inspect_status(state), "failed");
    events.push(retried);
    assert_eq!(
        derive_lifecycle_state_from_events(&events),
        LifecycleState::Active
    );
}
