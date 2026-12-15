#![forbid(unsafe_code)]
#![allow(
    clippy::arithmetic_side_effects,
    clippy::as_conversions,
    clippy::get_first,
    clippy::indexing_slicing
)]

use vb_core::ids::{ActionId, RunId, SlotIdx, StepIdx};
use vb_runtime::journal::{RuntimeJournal, RuntimeJournalEvent, VolatileRuntimeJournal};

#[test]
fn step_succeeded_carries_attempt_and_round_trips() -> proptest::test_runner::TestCaseResult {
    let run = RunId::new(1);
    let step = StepIdx::new(2);
    let output = SlotIdx::new(3);
    let attempt: u16 = 7;

    let event = RuntimeJournalEvent::StepSucceeded {
        run,
        step,
        output,
        attempt,
    };

    match &event {
        RuntimeJournalEvent::StepSucceeded {
            run: r,
            step: s,
            output: o,
            attempt: a,
        } => {
            proptest::prop_assert_eq!(*r, run);
            proptest::prop_assert_eq!(*s, step);
            proptest::prop_assert_eq!(*o, output);
            proptest::prop_assert_eq!(*a, 7);
        }
        other => {
            return Err(proptest::test_runner::TestCaseError::fail(format!(
                "Expected StepSucceeded, got {:?}",
                other
            )));
        }
    }

    let encoded = postcard::to_allocvec(&event).map_err(|e| {
        proptest::test_runner::TestCaseError::fail(format!("encoding should succeed: {e:?}"))
    })?;
    let decoded: RuntimeJournalEvent = postcard::from_bytes(&encoded).map_err(|e| {
        proptest::test_runner::TestCaseError::fail(format!("decoding should succeed: {e:?}"))
    })?;

    match decoded {
        RuntimeJournalEvent::StepSucceeded {
            run: r,
            step: s,
            output: o,
            attempt: a,
        } => {
            proptest::prop_assert_eq!(r, run);
            proptest::prop_assert_eq!(s, step);
            proptest::prop_assert_eq!(o, output);
            proptest::prop_assert_eq!(a, 7, "attempt should round-trip correctly");
        }
        other => {
            return Err(proptest::test_runner::TestCaseError::fail(format!(
                "Expected StepSucceeded after round-trip, got {:?}",
                other
            )));
        }
    }
    Ok(())
}

#[test]
fn action_failed_carries_attempt_and_round_trips() -> proptest::test_runner::TestCaseResult {
    let run = RunId::new(42);
    let step = StepIdx::new(5);
    let action = ActionId::new(99);
    let attempt: u16 = 13;

    let event = RuntimeJournalEvent::ActionFailed {
        run,
        step,
        action,
        attempt,
    };

    match &event {
        RuntimeJournalEvent::ActionFailed {
            run: r,
            step: s,
            action: a,
            attempt: att,
        } => {
            proptest::prop_assert_eq!(*r, run);
            proptest::prop_assert_eq!(*s, step);
            proptest::prop_assert_eq!(*a, action);
            proptest::prop_assert_eq!(*att, 13);
        }
        other => {
            return Err(proptest::test_runner::TestCaseError::fail(format!(
                "Expected ActionFailed, got {:?}",
                other
            )));
        }
    }

    let encoded = postcard::to_allocvec(&event).map_err(|e| {
        proptest::test_runner::TestCaseError::fail(format!("encoding should succeed: {e:?}"))
    })?;
    let decoded: RuntimeJournalEvent = postcard::from_bytes(&encoded).map_err(|e| {
        proptest::test_runner::TestCaseError::fail(format!("decoding should succeed: {e:?}"))
    })?;

    match decoded {
        RuntimeJournalEvent::ActionFailed {
            run: r,
            step: s,
            action: a,
            attempt: att,
        } => {
            proptest::prop_assert_eq!(r, run);
            proptest::prop_assert_eq!(s, step);
            proptest::prop_assert_eq!(a, action);
            proptest::prop_assert_eq!(att, 13, "attempt should round-trip correctly");
        }
        other => {
            return Err(proptest::test_runner::TestCaseError::fail(format!(
                "Expected ActionFailed after round-trip, got {:?}",
                other
            )));
        }
    }
    Ok(())
}

#[test]
fn step_succeeded_attempt_one_round_trips() -> proptest::test_runner::TestCaseResult {
    let event = RuntimeJournalEvent::StepSucceeded {
        run: RunId::new(1),
        step: StepIdx::ZERO,
        output: SlotIdx::ZERO,
        attempt: 1,
    };

    let encoded = postcard::to_allocvec(&event).map_err(|e| {
        proptest::test_runner::TestCaseError::fail(format!("encoding should succeed: {e:?}"))
    })?;
    let decoded: RuntimeJournalEvent = postcard::from_bytes(&encoded).map_err(|e| {
        proptest::test_runner::TestCaseError::fail(format!("decoding should succeed: {e:?}"))
    })?;

    match decoded {
        RuntimeJournalEvent::StepSucceeded { attempt: a, .. } => {
            proptest::prop_assert_eq!(a, 1);
        }
        other => {
            return Err(proptest::test_runner::TestCaseError::fail(format!(
                "Expected StepSucceeded, got {:?}",
                other
            )));
        }
    }
    Ok(())
}

#[test]
fn action_failed_max_attempt_round_trips() -> proptest::test_runner::TestCaseResult {
    let event = RuntimeJournalEvent::ActionFailed {
        run: RunId::new(1),
        step: StepIdx::ZERO,
        action: ActionId::new(0),
        attempt: u16::MAX,
    };

    let encoded = postcard::to_allocvec(&event).map_err(|e| {
        proptest::test_runner::TestCaseError::fail(format!("encoding should succeed: {e:?}"))
    })?;
    let decoded: RuntimeJournalEvent = postcard::from_bytes(&encoded).map_err(|e| {
        proptest::test_runner::TestCaseError::fail(format!("decoding should succeed: {e:?}"))
    })?;

    match decoded {
        RuntimeJournalEvent::ActionFailed { attempt: a, .. } => {
            proptest::prop_assert_eq!(a, u16::MAX);
        }
        other => {
            return Err(proptest::test_runner::TestCaseError::fail(format!(
                "Expected ActionFailed, got {:?}",
                other
            )));
        }
    }
    Ok(())
}

#[test]
fn step_succeeded_attempt_zero_serializes() -> proptest::test_runner::TestCaseResult {
    let event = RuntimeJournalEvent::StepSucceeded {
        run: RunId::new(1),
        step: StepIdx::ZERO,
        output: SlotIdx::ZERO,
        attempt: 0,
    };

    let encoded = postcard::to_allocvec(&event).map_err(|e| {
        proptest::test_runner::TestCaseError::fail(format!("encoding should succeed: {e:?}"))
    })?;
    let decoded: RuntimeJournalEvent = postcard::from_bytes(&encoded).map_err(|e| {
        proptest::test_runner::TestCaseError::fail(format!("decoding should succeed: {e:?}"))
    })?;

    match decoded {
        RuntimeJournalEvent::StepSucceeded { attempt: a, .. } => {
            proptest::prop_assert_eq!(a, 0);
        }
        other => {
            return Err(proptest::test_runner::TestCaseError::fail(format!(
                "Expected StepSucceeded, got {:?}",
                other
            )));
        }
    }
    Ok(())
}

#[test]
fn volatile_journal_preserves_step_succeeded_attempt() -> proptest::test_runner::TestCaseResult {
    let journal = VolatileRuntimeJournal::new();
    let run = RunId::new(99);
    let step = StepIdx::new(7);
    let output = SlotIdx::new(4);
    let attempt: u16 = 12;

    let event = RuntimeJournalEvent::StepSucceeded {
        run,
        step,
        output,
        attempt,
    };

    journal.append(event).map_err(|e| {
        proptest::test_runner::TestCaseError::fail(format!("append should succeed: {e:?}"))
    })?;

    let events = journal.snapshot().map_err(|e| {
        proptest::test_runner::TestCaseError::fail(format!("snapshot should succeed: {e:?}"))
    })?;
    let [event] = events.as_slice() else {
        return Err(proptest::test_runner::TestCaseError::fail(format!(
            "expected exactly one event, got {events:?}"
        )));
    };
    match event {
        RuntimeJournalEvent::StepSucceeded {
            run: r,
            step: s,
            output: o,
            attempt: a,
        } => {
            proptest::prop_assert_eq!(*r, run);
            proptest::prop_assert_eq!(*s, step);
            proptest::prop_assert_eq!(*o, output);
            proptest::prop_assert_eq!(*a, attempt);
        }
        other => {
            return Err(proptest::test_runner::TestCaseError::fail(format!(
                "Expected StepSucceeded, got {:?}",
                other
            )));
        }
    }
    Ok(())
}

#[test]
fn volatile_journal_preserves_action_failed_attempt() -> proptest::test_runner::TestCaseResult {
    let journal = VolatileRuntimeJournal::new();
    let run = RunId::new(77);
    let step = StepIdx::new(3);
    let action = ActionId::new(55);
    let attempt: u16 = 9;

    let event = RuntimeJournalEvent::ActionFailed {
        run,
        step,
        action,
        attempt,
    };

    journal.append(event).map_err(|e| {
        proptest::test_runner::TestCaseError::fail(format!("append should succeed: {e:?}"))
    })?;

    let events = journal.snapshot().map_err(|e| {
        proptest::test_runner::TestCaseError::fail(format!("snapshot should succeed: {e:?}"))
    })?;
    let [event] = events.as_slice() else {
        return Err(proptest::test_runner::TestCaseError::fail(format!(
            "expected exactly one event, got {events:?}"
        )));
    };
    match event {
        RuntimeJournalEvent::ActionFailed {
            run: r,
            step: s,
            action: a,
            attempt: att,
        } => {
            proptest::prop_assert_eq!(*r, run);
            proptest::prop_assert_eq!(*s, step);
            proptest::prop_assert_eq!(*a, action);
            proptest::prop_assert_eq!(*att, attempt);
        }
        other => {
            return Err(proptest::test_runner::TestCaseError::fail(format!(
                "Expected ActionFailed, got {:?}",
                other
            )));
        }
    }
    Ok(())
}

#[test]
fn other_journal_variants_still_work() -> proptest::test_runner::TestCaseResult {
    let journal = VolatileRuntimeJournal::new();

    let submitted = RuntimeJournalEvent::RunSubmitted {
        run: RunId::new(1),
        workflow: vb_core::ids::WorkflowDigest::from_bytes([1; 32]),
    };
    proptest::prop_assert_eq!(journal.append(submitted), Ok(()));

    let finished = RuntimeJournalEvent::RunFinished {
        run: RunId::new(1),
        result: SlotIdx::ZERO,
        attempt: 1,
    };
    proptest::prop_assert_eq!(journal.append(finished), Ok(()));

    let scheduled = RuntimeJournalEvent::ActionScheduled {
        run: RunId::new(1),
        step: StepIdx::ZERO,
        action: ActionId::new(0),
    };
    proptest::prop_assert_eq!(journal.append(scheduled), Ok(()));

    let events = journal.snapshot().map_err(|e| {
        proptest::test_runner::TestCaseError::fail(format!("snapshot should succeed: {e:?}"))
    })?;
    proptest::prop_assert_eq!(events.len(), 3);
    Ok(())
}

#[test]
fn run_id_method_works_for_variants_with_attempt() {
    let run = RunId::new(123);

    let step_succeeded = RuntimeJournalEvent::StepSucceeded {
        run,
        step: StepIdx::ZERO,
        output: SlotIdx::ZERO,
        attempt: 5,
    };
    assert_eq!(step_succeeded.run_id(), run);

    let action_failed = RuntimeJournalEvent::ActionFailed {
        run,
        step: StepIdx::ZERO,
        action: ActionId::new(0),
        attempt: 5,
    };
    assert_eq!(action_failed.run_id(), run);
}
