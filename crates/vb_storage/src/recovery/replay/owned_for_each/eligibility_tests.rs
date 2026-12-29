use super::*;
use crate::EventSeq;
use crate::test_assertions::TestResult;
use vb_core::ids::{ActionId, BlobId, ListId, ObjectId, RunId, SymbolId};

#[test]
fn retained_handles_after_scalar_inputs_need_a_store() {
    let scalar = (SlotIdx::ZERO, SlotValue::I64(7), Taint::Secret);
    assert!(!retained_handles_require_store(&[]));
    assert!(!retained_handles_require_store(&[scalar]));
    for handle in [
        SlotValue::Symbol(SymbolId::new(0)),
        SlotValue::List(ListId::new(0)),
        SlotValue::Object(ObjectId::new(0)),
        SlotValue::Blob(BlobId::new(0)),
    ] {
        let inputs = [scalar, (SlotIdx::new(1), handle, Taint::Clean)];
        assert!(retained_handles_require_store(&inputs));
    }
}

#[test]
fn routed_failure_needs_supported_rows_and_retained_roots() -> TestResult {
    let plan = crate::recovery::tests::deterministic_plan()?;
    let run = RunId::new(5);
    let step = StepIdx::ZERO;
    let failed = JournalEvent::StepFailed {
        run,
        seq: EventSeq::ZERO,
        step,
        attempt: 1,
    };
    let events = std::slice::from_ref(&failed);
    let roots = [(SlotIdx::ZERO, SlotValue::Blob(BlobId::new(1)), Taint::Clean)];
    check_assert_eq!(eligibility(&plan), Some(false));
    check_condition!(!can_replay_owned_trace(&[], &plan, &[], None));
    check_condition!(can_replay_owned_trace(events, &plan, &[], None));
    check_condition!(!can_replay_owned_trace(events, &plan, &roots, None));
    let scheduled = JournalEvent::ActionScheduled {
        run,
        seq: EventSeq::new(1),
        step,
        action: ActionId::new(0),
        attempt: 1,
    };
    check_condition!(!can_replay_owned_trace(
        &[failed, scheduled],
        &plan,
        &[],
        None
    ));
    Ok(())
}
