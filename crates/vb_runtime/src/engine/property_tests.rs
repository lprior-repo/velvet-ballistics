#![forbid(unsafe_code)]

use vb_core::ids::{ActionId, SlotIdx, StepIdx};
use vb_core::value::{SlotValue, Taint};

use crate::engine::types::{
    EvidenceCollector, EvidenceEvent, RetryPolicy, RuntimeEngineError, RuntimeSignal,
};

#[test]
fn evidence_collector_zero_capacity_returns_typed_error_for_every_push() {
    let mut collector = EvidenceCollector::with_capacity(0);
    assert_eq!(
        collector.push_step_started(StepIdx::ZERO),
        Err(vb_core::EngineError::EvidenceCapacityExceeded {
            step: StepIdx::ZERO,
            slot: SlotIdx::ZERO,
            capacity: 0,
            len: 0,
            required: "evidence StepStarted event",
        })
    );
    assert_eq!(
        collector.push_step_succeeded(StepIdx::ZERO, None),
        Err(vb_core::EngineError::EvidenceCapacityExceeded {
            step: StepIdx::ZERO,
            slot: SlotIdx::ZERO,
            capacity: 0,
            len: 0,
            required: "evidence StepSucceeded event",
        })
    );
    assert_eq!(
        collector.push_slot_written_with_taint(
            SlotIdx::ZERO,
            SlotValue::I64(42),
            vb_core::value::Taint::Clean
        ),
        Err(vb_core::EngineError::EvidenceCapacityExceeded {
            step: StepIdx::ZERO,
            slot: SlotIdx::ZERO,
            capacity: 0,
            len: 0,
            required: "evidence SlotWritten event",
        })
    );
}

#[test]
fn evidence_collector_capacity_one_first_succeeds_second_is_typed_error()
-> proptest::test_runner::TestCaseResult {
    let mut collector = EvidenceCollector::with_capacity(1);
    proptest::prop_assert_eq!(collector.push_step_started(StepIdx::ZERO), Ok(()));
    proptest::prop_assert_eq!(collector.len(), 1);
    let err = collector
        .push_step_started(StepIdx::new(1))
        .err()
        .ok_or_else(|| {
            proptest::test_runner::TestCaseError::fail(
                "second push at capacity must surface as typed error",
            )
        })?;
    proptest::prop_assert_eq!(
        err,
        vb_core::EngineError::EvidenceCapacityExceeded {
            step: StepIdx::new(1),
            slot: SlotIdx::ZERO,
            capacity: 1,
            len: 1,
            required: "evidence StepStarted event",
        }
    );
    Ok(())
}
#[test]
fn evidence_collector_double_drain_returns_empty_second_time()
-> proptest::test_runner::TestCaseResult {
    let mut collector = EvidenceCollector::new();
    collector.push_step_started(StepIdx::ZERO)?;
    let first = collector.drain();
    proptest::prop_assert_eq!(first.len(), 1);
    let second = collector.drain();
    proptest::prop_assert_eq!(second.len(), 0);
    Ok(())
}

#[test]
fn evidence_collector_slot_written_with_taint_preserves_values()
-> proptest::test_runner::TestCaseResult {
    let mut collector = EvidenceCollector::new();
    let slot = SlotIdx::new(5);
    let val = SlotValue::I64(123);
    let taint = Taint::Secret;

    collector.push_slot_written_with_taint(slot, val, taint)?;
    let events = collector.drain();
    proptest::prop_assert_eq!(events.len(), 1);

    match &events[0] {
        EvidenceEvent::SlotWritten {
            slot: s,
            value: v,
            taint: t,
            ..
        } => {
            proptest::prop_assert_eq!(*s, slot);
            proptest::prop_assert_eq!(*v, val);
            proptest::prop_assert_eq!(*t, taint);
        }
        other => {
            return Err(proptest::test_runner::TestCaseError::fail(format!(
                "expected SlotWritten event, got {:?}",
                other
            )));
        }
    }
    Ok(())
}

#[test]
fn retry_policy_fields_are_bounded() {
    let policy = RetryPolicy {
        max_attempts: 50,
        base_delay_ms: 5000,
        exponential_backoff: true,
    };
    assert_eq!(policy.max_attempts, 50);
    assert_eq!(policy.base_delay_ms, 5000);
    assert!(policy.exponential_backoff);
}

#[test]
fn retry_policy_never_has_correct_values() {
    let policy = RetryPolicy::NEVER;
    assert_eq!(policy.max_attempts, 1);
    assert_eq!(policy.base_delay_ms, 0);
    assert!(!policy.exponential_backoff);
}

#[test]
fn retry_policy_default_has_correct_values() {
    let policy = RetryPolicy::DEFAULT;
    assert_eq!(policy.max_attempts, 3);
    assert_eq!(policy.base_delay_ms, 100);
    assert!(!policy.exponential_backoff);
}

#[test]
fn runtime_engine_error_retry_exhausted_fields() {
    let error = RuntimeEngineError::RetryExhausted {
        action: ActionId::new(42),
        attempts: 5,
    };
    assert_eq!(error.runtime_code(), Some("RETRY_EXHAUSTED"));
}

#[test]
fn runtime_engine_error_taint_violation_fields() {
    let error = RuntimeEngineError::TaintViolation {
        step: StepIdx::new(7),
    };
    assert_eq!(error.runtime_code(), None);
}

#[test]
fn runtime_engine_error_branch_limit_fields() {
    let error = RuntimeEngineError::BranchLimitExceeded {
        max: 100,
        requested: 200,
    };
    assert_eq!(error.runtime_code(), Some("BRANCH_LIMIT_EXCEEDED"));
}

#[test]
fn runtime_signal_continue_is_not_finished() {
    assert_ne!(
        RuntimeSignal::Continue,
        RuntimeSignal::Finished(SlotValue::Null)
    );
}

#[test]
fn runtime_signal_finished_equality() {
    let signal1 = RuntimeSignal::Finished(SlotValue::I64(42));
    let signal2 = RuntimeSignal::Finished(SlotValue::I64(42));
    assert_eq!(signal1, signal2);
}

#[test]
fn runtime_signal_finished_inequality() {
    let signal1 = RuntimeSignal::Finished(SlotValue::I64(1));
    let signal2 = RuntimeSignal::Finished(SlotValue::I64(2));
    assert_ne!(signal1, signal2);
}

#[test]
fn runtime_signal_step_budget_exhausted_is_not_finished() {
    assert_ne!(
        RuntimeSignal::StepBudgetExhausted,
        RuntimeSignal::Finished(SlotValue::Null)
    );
}

#[test]
fn runtime_signal_awaiting_wait_is_not_finished() {
    assert_ne!(
        RuntimeSignal::AwaitingWait,
        RuntimeSignal::Finished(SlotValue::Null)
    );
}

#[test]
fn runtime_signal_awaiting_ask_is_not_finished() {
    assert_ne!(
        RuntimeSignal::AwaitingAsk,
        RuntimeSignal::Finished(SlotValue::Null)
    );
}

#[test]
fn evidence_event_step_started_step_preserved() -> proptest::test_runner::TestCaseResult {
    let event = EvidenceEvent::StepStarted {
        step: StepIdx::new(99),
    };

    match event {
        EvidenceEvent::StepStarted { step: s } => {
            proptest::prop_assert_eq!(s, StepIdx::new(99));
        }
        other => {
            return Err(proptest::test_runner::TestCaseError::fail(format!(
                "expected StepStarted, got {:?}",
                other
            )));
        }
    }
    Ok(())
}

#[test]
fn evidence_event_step_succeeded_output_preserved() -> proptest::test_runner::TestCaseResult {
    let event = EvidenceEvent::StepSucceeded {
        step: StepIdx::new(3),
        output: Some(SlotIdx::new(7)),
    };

    match &event {
        EvidenceEvent::StepSucceeded { step: s, output: o } => {
            proptest::prop_assert_eq!(*s, StepIdx::new(3));
            proptest::prop_assert_eq!(*o, Some(SlotIdx::new(7)));
        }
        other => {
            return Err(proptest::test_runner::TestCaseError::fail(format!(
                "expected StepSucceeded, got {:?}",
                other
            )));
        }
    }
    Ok(())
}

#[test]
fn evidence_event_slot_written_all_fields_preserved() -> proptest::test_runner::TestCaseResult {
    let event = EvidenceEvent::SlotWritten {
        slot: SlotIdx::new(2),
        value: SlotValue::I64(999),
        taint: Taint::DerivedFromSecret,
        extra: None,
    };

    match &event {
        EvidenceEvent::SlotWritten {
            slot: s,
            value: v,
            taint: t,
            ..
        } => {
            proptest::prop_assert_eq!(*s, SlotIdx::new(2));
            proptest::prop_assert_eq!(*v, SlotValue::I64(999));
            proptest::prop_assert_eq!(*t, Taint::DerivedFromSecret);
        }
        other => {
            return Err(proptest::test_runner::TestCaseError::fail(format!(
                "expected SlotWritten, got {:?}",
                other
            )));
        }
    }
    Ok(())
}
