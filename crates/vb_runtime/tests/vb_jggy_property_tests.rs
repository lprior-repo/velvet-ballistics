#![forbid(unsafe_code)]
#![allow(
    clippy::arithmetic_side_effects,
    clippy::as_conversions,
    clippy::get_first,
    clippy::indexing_slicing
)]

use proptest::prop_assert;
use proptest::prop_assert_eq;
use proptest::prop_assume;
use proptest::proptest;
use proptest::test_runner::TestCaseError;
use vb_core::action::ActionTicket;
use vb_core::ids::{ActionId, RunId, SeqNo, SlotIdx, StepIdx};

use vb_runtime::RuntimeError;
use vb_runtime::primitives::collect::CollectStates;
use vb_runtime::shard::helpers::{
    new_action_attempts, normalize_scheduled_ticket, record_scheduled_attempt,
};
use vb_runtime::shard::types::RunState;

fn make_run_state(step_count: u16, action_attempts: &[u16]) -> Result<RunState, String> {
    use vb_core::frame::RunFrame;
    use vb_core::ids::WorkflowDigest;
    use vb_core::value_store::ValueStore;
    use vb_core::workflow::{CompiledNodeKind, ResourceContract, WorkflowParts};

    let node = vb_core::workflow::node(
        StepIdx::ZERO,
        CompiledNodeKind::Do {
            action: ActionId::new(0),
            input: SlotIdx::new(0),
        },
        Some(SlotIdx::new(1)),
        Some(StepIdx::new(1)),
    );
    let finish = vb_core::workflow::node(
        StepIdx::new(1),
        CompiledNodeKind::Finish {
            result: SlotIdx::new(1),
        },
        None,
        None,
    );
    let parts = WorkflowParts {
        semantic_source_identity: None,
        source_metadata: None,
        name: Box::from("prop_test"),
        digest: WorkflowDigest::from_bytes([1; 32]),
        nodes: Box::from([node, finish]),
        expressions: Box::from([]),
        accessors: Box::from([]),
        constants: Box::from([]),
        slot_count: 2,
        symbols_count: 0,
        entry: StepIdx::ZERO,
        step_names: Box::from([]),
        resource_contract: ResourceContract::DEFAULT,
        input_slots: Box::from([vb_core::CompiledInputSlot {
            slot: vb_core::SlotIdx::new(0),
            kind: vb_core::InputSlotKind::Any,
            constraint: vb_core::CompiledInputConstraint::required(),
        }]),
    };
    let workflow = vb_core::workflow::CompiledWorkflow::try_from_parts(parts)
        .map_err(|e| format!("workflow construction failed: {}", e))?;
    let frame_steps = step_count.max(2);
    let frame = RunFrame::new(RunId::new(1), StepIdx::ZERO, frame_steps, 2)
        .map_err(|e| format!("frame construction failed: {}", e))?;
    let store = ValueStore::new();

    let mut attempts = new_action_attempts(frame_steps);
    attempts
        .get_mut(..action_attempts.len())
        .ok_or("fixture has more attempts than steps")?
        .copy_from_slice(action_attempts);

    Ok(RunState {
        run_attempt: core::num::NonZeroU16::MIN,
        registered_execution: vb_runtime::shard::types::RegisteredExecutionMode::Live,
        frame,
        workflow,
        store,
        action_attempts: attempts,
        admission: None,
        run_started_millis: None,
        collect_states: CollectStates::new(),
        journal_bytes_written: 0,
        action_contracts: Box::new([]),
    })
}

fn make_ticket(step: StepIdx, attempt: u16, capacity: u16) -> ActionTicket {
    ActionTicket {
        run: RunId::new(1),
        step,
        seq: SeqNo::ZERO,
        action: ActionId::new(0),
        run_attempt: 1,
        attempt,
        idempotency_key: 0,
        capacity,
        fencing_token: 0,
    }
}

fn first_attempt(state: &RunState) -> Result<u16, TestCaseError> {
    state
        .action_attempts
        .first()
        .copied()
        .ok_or_else(|| TestCaseError::fail("missing action attempt"))
}

fn expected_completion(current: u16, attempt: u16, capacity: u16) -> Result<(), RuntimeError> {
    if attempt > capacity {
        Err(RuntimeError::AttemptBeyondMax {
            attempt,
            max: capacity,
        })
    } else if attempt < current {
        Err(RuntimeError::StaleAttempt {
            incoming: attempt,
            current,
        })
    } else if attempt > current {
        Err(RuntimeError::InvalidActionCompletion)
    } else {
        Ok(())
    }
}

proptest! {
    #[test]
    fn record_scheduled_attempt_never_decreases(
        step_count in 1u16..=20,
        initial_attempt in 0u16..=10,
        ticket_attempt in 0u16..=10,
    ) {
        let step = StepIdx::ZERO;
        let mut state = match make_run_state(step_count, &[initial_attempt]) {
            Ok(s) => s,
            Err(error) => return Err(TestCaseError::fail(format!("{error:?}"))),
        };
        let ticket = make_ticket(step, ticket_attempt, 10);

        prop_assert_eq!(state.action_attempts.first().copied(), Some(initial_attempt));
        let before = first_attempt(&state)?;
        record_scheduled_attempt(&mut state, ticket);
        let after = first_attempt(&state)?;

        prop_assert_eq!(after, initial_attempt.max(ticket_attempt));
        prop_assert!(
            after >= before,
            "action_attempts[0] went from {before} to {after} (should never decrease)"
        );
    }

    #[test]
    fn action_attempts_monotonic_over_sequence(
        initial in 0u16..=5,
        attempts in proptest::collection::vec(1u16..=10, 3..=5),
    ) {
        let step = StepIdx::ZERO;
        let step_count = 1u16;
        let mut state = match make_run_state(step_count, &[initial]) {
            Ok(s) => s,
            Err(error) => return Err(TestCaseError::fail(format!("{error:?}"))),
        };

        let mut prev = initial;
        for ticket_attempt in attempts {
            let ticket = make_ticket(step, ticket_attempt, 10);
            record_scheduled_attempt(&mut state, ticket);
            let curr = first_attempt(&state)?;
            prop_assert!(
                curr >= prev,
                "Monotonicity violated: {} -> {}",
                prev, curr
            );
            prop_assert_eq!(curr, prev.max(ticket_attempt));
            prev = curr;
        }
    }

    #[test]
    fn a_completion_is_judged_by_its_attempt(
        current in 0u16..=10,
        ticket_attempt in 1u16..=12,
        capacity in 1u16..=10,
    ) {
        let mut state = make_run_state(1, &[current]).map_err(TestCaseError::fail)?;
        prop_assert_eq!(state.frame.mark_running(StepIdx::ZERO), Ok(()));
        let ticket = make_ticket(StepIdx::ZERO, ticket_attempt, capacity);
        let expected = expected_completion(current, ticket_attempt, capacity);
        let result = vb_runtime::shard::helpers::validate_action_completion(&state, ticket);
        prop_assert_eq!(result, expected);
    }

    #[test]
    fn stale_attempt_rejected_when_less_than_current(
        current in 1u16..=10,
        ticket_attempt in 1u16..10,
    ) {
        prop_assume!(ticket_attempt < current);

        let step_count = 1u16;
        let mut state = match make_run_state(step_count, &[current]) {
            Ok(s) => s,
            Err(error) => return Err(TestCaseError::fail(format!("{error:?}"))),
        };
        prop_assert_eq!(state.frame.mark_running(StepIdx::ZERO), Ok(()));

        let ticket = make_ticket(StepIdx::ZERO, ticket_attempt, 10);
        let result = vb_runtime::shard::helpers::validate_action_completion(&state, ticket);

        match result {
            Err(RuntimeError::StaleAttempt { incoming, current: curr }) => {
                prop_assert_eq!(incoming, ticket_attempt);
                prop_assert_eq!(curr, current);
            }
            other => {
                prop_assert!(
                    false,
                    "Expected StaleAttempt {{ incoming: {}, current: {} }}, got {:?}",
                    ticket_attempt, current, other
                );
            }
        }
    }

    #[test]
    fn validate_ticket_attempt_capacity_bound(
        current in 0u16..=5,
        capacity in 1u16..=10,
        ticket_attempt in 1u16..=10,
    ) {
        let attempt = if ticket_attempt <= capacity {
            ticket_attempt
        } else {
            capacity + 1
        };

        let step_count = 1u16;
        let mut state = match make_run_state(step_count, &[current]) {
            Ok(s) => s,
            Err(error) => return Err(TestCaseError::fail(format!("{error:?}"))),
        };
        prop_assert_eq!(state.frame.mark_running(StepIdx::ZERO), Ok(()));

        let ticket = make_ticket(StepIdx::ZERO, attempt, capacity);
        let result = vb_runtime::shard::helpers::validate_action_completion(&state, ticket);

        let expected = expected_completion(current, attempt, capacity);
        prop_assert_eq!(&result, &expected);
        match result {
            Ok(()) => {
                prop_assert!(
                    attempt <= capacity,
                    "Ok(()) but attempt({}) > capacity({})",
                    attempt, capacity
                );
            }
            Err(RuntimeError::AttemptBeyondMax { attempt: a, max: c }) => {
                prop_assert_eq!(a, attempt);
                prop_assert_eq!(c, capacity);
            }
            Err(error) => {
                let expected = if attempt > capacity {
                    "AttemptBeyondMax"
                } else if attempt < current {
                    "StaleAttempt"
                } else if attempt > current {
                    "InvalidActionCompletion"
                } else {
                    "Ok"
                };
                prop_assert!(
                    (attempt > capacity
                        && matches!(error, RuntimeError::AttemptBeyondMax { .. }))
                        || (attempt < current && matches!(error, RuntimeError::StaleAttempt { .. }))
                        || (attempt > current
                            && matches!(error, RuntimeError::InvalidActionCompletion)),
                    "unexpected {error:?} for attempt {attempt}, capacity {capacity}, current {current}; expected {expected}"
                );
            }
        }
    }

    #[test]
    fn normalize_scheduled_ticket_respects_capacity(
        current in 0u16..=5,
        ticket_attempt in 0u16..=10,
        capacity in 1u16..=5,
    ) {
        let step_count = 1u16;
        let state = match make_run_state(step_count, &[current]) {
            Ok(s) => s,
            Err(error) => return Err(TestCaseError::fail(format!("{error:?}"))),
        };
        let ticket = make_ticket(StepIdx::ZERO, ticket_attempt, capacity);

        let result = normalize_scheduled_ticket(&state, ticket);

        let expected_attempt = current.max(ticket_attempt).max(1);
        let expected = if expected_attempt > capacity {
            Err(RuntimeError::AttemptBeyondMax { attempt: expected_attempt, max: capacity })
        } else {
            Ok(ActionTicket { attempt: expected_attempt, ..ticket })
        };
        prop_assert_eq!(&result, &expected);
        match result {
            Ok(normalized) => {
                prop_assert!(
                    normalized.attempt <= capacity,
                    "Normalized attempt({}) exceeds capacity({})",
                    normalized.attempt, capacity
                );
            }
            Err(RuntimeError::AttemptBeyondMax { attempt: a, max: c }) => {
                prop_assert!(a > c);
            }
            Err(e) => {
                prop_assert!(
                    false,
                    "Unexpected error {:?} for current={}, attempt={}, capacity={}",
                    e, current, ticket_attempt, capacity
                );
            }
        }
    }

    #[test]
    fn action_attempts_at_least_one_after_first_dispatch(
        initial in 0u16..=0,
    ) {
        let step = StepIdx::ZERO;
        let step_count = 1u16;
        let mut state = match make_run_state(step_count, &[initial]) {
            Ok(s) => s,
            Err(error) => return Err(TestCaseError::fail(format!("{error:?}"))),
        };

        let ticket = make_ticket(step, 1, 3);
        record_scheduled_attempt(&mut state, ticket);

        let after = first_attempt(&state)?;
        prop_assert!(
            after >= 1,
            "action_attempts[0] should be >= 1 after first dispatch, got {}",
            after
        );
    }
}

#[test]
fn record_scheduled_attempt_zero_attempt_is_noop() -> proptest::test_runner::TestCaseResult {
    let mut state =
        make_run_state(3, &[5, 5, 5]).map_err(proptest::test_runner::TestCaseError::fail)?;
    let ticket = make_ticket(StepIdx::ZERO, 0, 10);

    record_scheduled_attempt(&mut state, ticket);

    proptest::prop_assert_eq!(state.action_attempts.get(0).copied(), Some(5));
    proptest::prop_assert_eq!(state.action_attempts.get(1).copied(), Some(5));
    proptest::prop_assert_eq!(state.action_attempts.get(2).copied(), Some(5));
    Ok(())
}

#[test]
fn record_scheduled_attempt_ignores_lower_attempt() -> proptest::test_runner::TestCaseResult {
    let mut state = make_run_state(1, &[5]).map_err(proptest::test_runner::TestCaseError::fail)?;
    let ticket = make_ticket(StepIdx::ZERO, 3, 10);

    record_scheduled_attempt(&mut state, ticket);

    proptest::prop_assert_eq!(state.action_attempts.get(0).copied(), Some(5));
    Ok(())
}

#[test]
fn record_scheduled_attempt_updates_to_higher_attempt() -> proptest::test_runner::TestCaseResult {
    let mut state = make_run_state(1, &[2]).map_err(proptest::test_runner::TestCaseError::fail)?;
    let ticket = make_ticket(StepIdx::ZERO, 7, 10);

    record_scheduled_attempt(&mut state, ticket);

    proptest::prop_assert_eq!(state.action_attempts.get(0).copied(), Some(7));
    Ok(())
}

#[test]
fn record_scheduled_attempt_oob_step_is_noop() -> proptest::test_runner::TestCaseResult {
    let mut state =
        make_run_state(2, &[0, 0]).map_err(proptest::test_runner::TestCaseError::fail)?;
    let ticket = make_ticket(StepIdx::new(99), 1, 10);

    record_scheduled_attempt(&mut state, ticket);

    proptest::prop_assert_eq!(state.action_attempts.get(0).copied(), Some(0));
    proptest::prop_assert_eq!(state.action_attempts.get(1).copied(), Some(0));
    Ok(())
}

#[test]
fn normalize_scheduled_ticket_first_attempt_becomes_one() -> proptest::test_runner::TestCaseResult {
    let state = make_run_state(1, &[0]).map_err(proptest::test_runner::TestCaseError::fail)?;
    let ticket = make_ticket(StepIdx::ZERO, 0, 3);

    let result = normalize_scheduled_ticket(&state, ticket).map_err(|e| {
        proptest::test_runner::TestCaseError::fail(format!("should succeed: {e:?}"))
    })?;

    proptest::prop_assert_eq!(result.attempt, 1, "first attempt should normalize to 1");
    Ok(())
}

#[test]
fn normalize_scheduled_ticket_preserves_higher_attempt() -> proptest::test_runner::TestCaseResult {
    let state = make_run_state(1, &[2]).map_err(proptest::test_runner::TestCaseError::fail)?;
    let ticket = make_ticket(StepIdx::ZERO, 1, 5);

    let result = normalize_scheduled_ticket(&state, ticket).map_err(|e| {
        proptest::test_runner::TestCaseError::fail(format!("should succeed: {e:?}"))
    })?;

    proptest::prop_assert_eq!(
        result.attempt,
        2,
        "should preserve max(current, ticket.attempt)"
    );
    Ok(())
}

#[test]
fn new_action_attempts_all_zeros() {
    for step_count in 0..=100 {
        let attempts = new_action_attempts(step_count);
        assert_eq!(attempts.len(), usize::from(step_count));
        assert!(attempts.iter().all(|&a| a == 0), "all should be 0");
    }
}
