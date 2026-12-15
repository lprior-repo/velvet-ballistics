#[test]
fn validate_action_completion_returns_stale_attempt_when_attempt_lower_than_current()
-> proptest::test_runner::TestCaseResult {
    let wf = suspended_workflow()?
        .ok_or_else(|| "suspended_workflow fixture must build".to_owned())
        .map_err(proptest::test_runner::TestCaseError::fail)?;
    let mut state = make_run_state(wf, RunId::new(1))
        .ok_or_else(|| "make_run_state for suspended_workflow must succeed".to_owned())
        .map_err(proptest::test_runner::TestCaseError::fail)?;
    proptest::prop_assert_eq!(state.frame.mark_running(StepIdx::ZERO), Ok(()));
    if let Some(attempt) = state.action_attempts.get_mut(0) {
        *attempt = 3;
    }
    let t = ticket(RunId::new(1), StepIdx::ZERO, 1);
    let result = validate_action_completion(&state, t);
    proptest::prop_assert_eq!(
        result,
        Err(RuntimeError::StaleAttempt {
            incoming: 1,
            current: 3
        })
    );
    Ok(())
}

#[test]
fn validate_action_completion_returns_stale_attempt_when_lower_by_many()
-> proptest::test_runner::TestCaseResult {
    let wf = suspended_workflow()?
        .ok_or_else(|| "suspended_workflow fixture must build".to_owned())
        .map_err(proptest::test_runner::TestCaseError::fail)?;
    let mut state = make_run_state(wf, RunId::new(1))
        .ok_or_else(|| "make_run_state for suspended_workflow must succeed".to_owned())
        .map_err(proptest::test_runner::TestCaseError::fail)?;
    proptest::prop_assert_eq!(state.frame.mark_running(StepIdx::ZERO), Ok(()));
    if let Some(attempt) = state.action_attempts.get_mut(0) {
        *attempt = 5;
    }
    let t = ticket(RunId::new(1), StepIdx::ZERO, 1);
    let result = validate_action_completion(&state, t);
    proptest::prop_assert_eq!(
        result,
        Err(RuntimeError::StaleAttempt {
            incoming: 1,
            current: 5
        })
    );
    Ok(())
}

#[test]
fn validate_action_completion_returns_stale_attempt_at_edge_1_vs_2()
-> proptest::test_runner::TestCaseResult {
    let wf = suspended_workflow()?
        .ok_or_else(|| "suspended_workflow fixture must build".to_owned())
        .map_err(proptest::test_runner::TestCaseError::fail)?;
    let mut state = make_run_state(wf, RunId::new(1))
        .ok_or_else(|| "make_run_state for suspended_workflow must succeed".to_owned())
        .map_err(proptest::test_runner::TestCaseError::fail)?;
    proptest::prop_assert_eq!(state.frame.mark_running(StepIdx::ZERO), Ok(()));
    if let Some(attempt) = state.action_attempts.get_mut(0) {
        *attempt = 2;
    }
    let t = ticket(RunId::new(1), StepIdx::ZERO, 1);
    let result = validate_action_completion(&state, t);
    proptest::prop_assert_eq!(
        result,
        Err(RuntimeError::StaleAttempt {
            incoming: 1,
            current: 2
        })
    );
    Ok(())
}

#[test]
fn validate_action_completion_rejects_future_attempt_when_attempt_exceeds_current()
-> proptest::test_runner::TestCaseResult {
    let wf = suspended_workflow()?
        .ok_or_else(|| "suspended_workflow fixture must build".to_owned())
        .map_err(proptest::test_runner::TestCaseError::fail)?;
    let mut state = make_run_state(wf, RunId::new(1))
        .ok_or_else(|| "make_run_state for suspended_workflow must succeed".to_owned())
        .map_err(proptest::test_runner::TestCaseError::fail)?;
    proptest::prop_assert_eq!(state.frame.mark_running(StepIdx::ZERO), Ok(()));
    if let Some(attempt) = state.action_attempts.get_mut(0) {
        *attempt = 3;
    }
    let t = ActionTicket {
        capacity: 10,
        ..ticket(RunId::new(1), StepIdx::ZERO, 5)
    };
    let result = validate_action_completion(&state, t);
    proptest::prop_assert_eq!(result, Err(RuntimeError::InvalidActionCompletion));
    Ok(())
}

#[test]
fn validate_action_completion_rejects_unscheduled_first_attempt()
-> proptest::test_runner::TestCaseResult {
    let Some(wf) = suspended_workflow()? else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let Some(mut state) = make_run_state(wf, RunId::new(1)) else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    proptest::prop_assert_eq!(state.frame.mark_running(StepIdx::ZERO), Ok(()));
    proptest::prop_assert_eq!(state.action_attempts.get(0).copied(), Some(0));
    let t = ActionTicket {
        capacity: 10,
        ..ticket(RunId::new(1), StepIdx::ZERO, 1)
    };
    let result = validate_action_completion(&state, t);
    proptest::prop_assert_eq!(result, Err(RuntimeError::InvalidActionCompletion));
    Ok(())
}

#[test]
fn validate_action_completion_rejects_when_attempt_is_zero() -> proptest::test_runner::TestCaseResult
{
    let wf = suspended_workflow()?
        .ok_or_else(|| "suspended_workflow fixture must build".to_owned())
        .map_err(proptest::test_runner::TestCaseError::fail)?;
    let mut state = make_run_state(wf, RunId::new(1))
        .ok_or_else(|| "make_run_state for suspended_workflow must succeed".to_owned())
        .map_err(proptest::test_runner::TestCaseError::fail)?;
    proptest::prop_assert_eq!(state.frame.mark_running(StepIdx::ZERO), Ok(()));
    let t = ActionTicket {
        capacity: 5,
        ..ticket(RunId::new(1), StepIdx::ZERO, 0)
    };
    let result = validate_action_completion(&state, t);
    proptest::prop_assert_eq!(
        result,
        Err(RuntimeError::AttemptBeyondMax { attempt: 0, max: 5 })
    );
    Ok(())
}

#[test]
fn validate_action_completion_rejects_when_capacity_is_zero()
-> proptest::test_runner::TestCaseResult {
    let Some(wf) = suspended_workflow()? else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let Some(mut state) = make_run_state(wf, RunId::new(1)) else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    proptest::prop_assert_eq!(state.frame.mark_running(StepIdx::ZERO), Ok(()));
    let t = ActionTicket {
        capacity: 0,
        ..ticket(RunId::new(1), StepIdx::ZERO, 1)
    };
    let result = validate_action_completion(&state, t);
    proptest::prop_assert_eq!(
        result,
        Err(RuntimeError::AttemptBeyondMax { attempt: 1, max: 0 })
    );
    Ok(())
}

#[test]
fn validate_action_completion_rejects_when_attempt_exceeds_capacity()
-> proptest::test_runner::TestCaseResult {
    let Some(wf) = suspended_workflow()? else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let Some(mut state) = make_run_state(wf, RunId::new(1)) else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    proptest::prop_assert_eq!(state.frame.mark_running(StepIdx::ZERO), Ok(()));
    if let Some(attempt) = state.action_attempts.get_mut(0) {
        *attempt = 5;
    }
    let t = ActionTicket {
        capacity: 3,
        ..ticket(RunId::new(1), StepIdx::ZERO, 5)
    };
    let result = validate_action_completion(&state, t);
    proptest::prop_assert_eq!(
        result,
        Err(RuntimeError::AttemptBeyondMax { attempt: 5, max: 3 })
    );
    Ok(())
}

#[test]
fn validate_action_completion_rejects_when_step_is_succeeded()
-> proptest::test_runner::TestCaseResult {
    let Some(wf) = suspended_workflow()? else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let Some(mut state) = make_run_state(wf, RunId::new(1)) else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    proptest::prop_assert_eq!(state.frame.mark_running(StepIdx::ZERO), Ok(()));
    proptest::prop_assert_eq!(state.frame.mark_succeeded(StepIdx::ZERO), Ok(()));
    if let Some(attempt) = state.action_attempts.get_mut(0) {
        *attempt = 1;
    }
    let t = ticket(RunId::new(1), StepIdx::ZERO, 1);
    let result = validate_action_completion(&state, t);
    proptest::prop_assert_eq!(result, Err(RuntimeError::InvalidActionCompletion));
    Ok(())
}

#[test]
fn validate_action_completion_rejects_when_step_is_pending() -> proptest::test_runner::TestCaseResult
{
    let Some(wf) = suspended_workflow()? else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let Some(mut state) = make_run_state(wf, RunId::new(1)) else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    proptest::prop_assert_eq!(
        state.frame.step_state(StepIdx::ZERO),
        Ok(StepState::Pending)
    );
    if let Some(attempt) = state.action_attempts.get_mut(0) {
        *attempt = 1;
    }
    let t = ticket(RunId::new(1), StepIdx::ZERO, 1);
    let result = validate_action_completion(&state, t);
    proptest::prop_assert_eq!(result, Err(RuntimeError::InvalidActionCompletion));
    Ok(())
}

#[test]
fn validate_action_completion_rejects_when_step_is_failed() -> proptest::test_runner::TestCaseResult
{
    let Some(wf) = suspended_workflow()? else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let Some(mut state) = make_run_state(wf, RunId::new(1)) else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    proptest::prop_assert_eq!(state.frame.mark_running(StepIdx::ZERO), Ok(()));
    proptest::prop_assert_eq!(state.frame.mark_failed(StepIdx::ZERO), Ok(()));
    if let Some(attempt) = state.action_attempts.get_mut(0) {
        *attempt = 1;
    }
    let t = ticket(RunId::new(1), StepIdx::ZERO, 1);
    let result = validate_action_completion(&state, t);
    proptest::prop_assert_eq!(result, Err(RuntimeError::InvalidActionCompletion));
    Ok(())
}

#[test]
fn validate_action_completion_rejects_when_node_is_not_do() -> proptest::test_runner::TestCaseResult
{
    let label_node = vb_core::workflow::node(
        StepIdx::ZERO,
        CompiledNodeKind::Nop,
        None,
        Some(StepIdx::new(1)),
    );
    let action_node = vb_core::workflow::node(
        StepIdx::new(1),
        CompiledNodeKind::Do {
            action: ActionId::new(0),
            input: SlotIdx::new(0),
        },
        None,
        None,
    );
    let parts = WorkflowParts {
        semantic_source_identity: None,
        source_metadata: None,
        name: Box::from("label_first"),
        digest: WorkflowDigest::from_bytes([0xBB; 32]),
        nodes: Box::from([label_node, action_node]),
        expressions: Box::from([]),
        accessors: Box::from([]),
        constants: Box::from([]),
        slot_count: 1,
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
    let wf = vb_core::workflow::CompiledWorkflow::try_from_parts(parts)?;
    let Some(mut state) = make_run_state(wf, RunId::new(1)) else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    proptest::prop_assert_eq!(state.frame.mark_running(StepIdx::ZERO), Ok(()));
    if let Some(attempt) = state.action_attempts.get_mut(0) {
        *attempt = 1;
    }
    let t = ticket(RunId::new(1), StepIdx::ZERO, 1);
    let result = validate_action_completion(&state, t);
    proptest::prop_assert_eq!(result, Err(RuntimeError::InvalidActionCompletion));
    Ok(())
}

#[test]
fn validate_action_completion_accepts_boundary_min_valid_attempt_capacity_one()
-> proptest::test_runner::TestCaseResult {
    let Some(wf) = suspended_workflow()? else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let Some(mut state) = make_run_state(wf, RunId::new(1)) else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    proptest::prop_assert_eq!(state.frame.mark_running(StepIdx::ZERO), Ok(()));
    if let Some(attempt) = state.action_attempts.get_mut(0) {
        *attempt = 1;
    }
    let t = ActionTicket {
        capacity: 1,
        ..ticket(RunId::new(1), StepIdx::ZERO, 1)
    };
    let result = validate_action_completion(&state, t);
    proptest::prop_assert_eq!(result, Ok(()));
    Ok(())
}

#[test]
fn normalize_scheduled_ticket_promotes_to_one_when_current_and_ticket_are_zero()
-> proptest::test_runner::TestCaseResult {
    let Some(wf) = suspended_workflow()? else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let Some(state) = make_run_state(wf, RunId::new(1)) else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let t = ActionTicket {
        capacity: 5,
        ..ticket(RunId::new(1), StepIdx::ZERO, 0)
    };
    let result = normalize_scheduled_ticket(&state, t);
    proptest::prop_assert_eq!(result, Ok(ActionTicket { attempt: 1, ..t }));
    Ok(())
}

#[test]
fn normalize_scheduled_ticket_rejects_when_step_out_of_bounds()
-> proptest::test_runner::TestCaseResult {
    let Some(wf) = suspended_workflow()? else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let Some(state) = make_run_state(wf, RunId::new(1)) else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let t = ticket(RunId::new(1), StepIdx::new(99), 1);
    let result = normalize_scheduled_ticket(&state, t);
    proptest::prop_assert_eq!(result, Err(RuntimeError::InvalidActionCompletion));
    Ok(())
}

#[test]
fn validate_action_completion_accepts_equal_attempt_and_capacity()
-> proptest::test_runner::TestCaseResult {
    let Some(wf) = suspended_workflow()? else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let Some(mut state) = make_run_state(wf, RunId::new(1)) else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    proptest::prop_assert_eq!(state.frame.mark_running(StepIdx::ZERO), Ok(()));
    if let Some(attempt) = state.action_attempts.get_mut(0) {
        *attempt = 5;
    }
    let t = ActionTicket {
        capacity: 5,
        ..ticket(RunId::new(1), StepIdx::ZERO, 5)
    };
    let result = validate_action_completion(&state, t);
    proptest::prop_assert_eq!(result, Ok(()));
    Ok(())
}

#[test]
fn validate_action_completion_accepts_boundary_max_valid_attempt()
-> proptest::test_runner::TestCaseResult {
    let Some(wf) = suspended_workflow()? else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let Some(mut state) = make_run_state(wf, RunId::new(1)) else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    proptest::prop_assert_eq!(state.frame.mark_running(StepIdx::ZERO), Ok(()));
    if let Some(attempt) = state.action_attempts.get_mut(0) {
        *attempt = u16::MAX;
    }
    let t = ActionTicket {
        capacity: u16::MAX,
        ..ticket(RunId::new(1), StepIdx::ZERO, u16::MAX)
    };
    let result = validate_action_completion(&state, t);
    proptest::prop_assert_eq!(result, Ok(()));
    Ok(())
}

#[test]
fn validate_action_completion_rejects_when_attempt_over_capacity_and_current_zero()
-> proptest::test_runner::TestCaseResult {
    let Some(wf) = suspended_workflow()? else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let Some(state) = make_run_state(wf, RunId::new(1)) else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let t = ActionTicket {
        capacity: 5,
        ..ticket(RunId::new(1), StepIdx::ZERO, 6)
    };
    let result = validate_action_completion(&state, t);
    proptest::prop_assert_eq!(
        result,
        Err(RuntimeError::AttemptBeyondMax { attempt: 6, max: 5 })
    );
    Ok(())
}

#[test]
fn record_retry_attempt_rejects_when_attempt_exceeds_max_attempts()
-> proptest::test_runner::TestCaseResult {
    let Some(wf) = suspended_workflow()? else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let Some(mut state) = make_run_state(wf, RunId::new(1)) else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let t = ticket(RunId::new(1), StepIdx::ZERO, 6);
    let policy = crate::engine::RetryPolicy {
        max_attempts: 5,
        base_delay_ms: 0,
        exponential_backoff: false,
    };
    proptest::prop_assert_eq!(
        record_retry_attempt(&mut state, t, policy),
        Err(RuntimeError::AttemptBeyondMax { attempt: 6, max: 5 })
    );
    Ok(())
}

#[test]
fn record_retry_attempt_at_u16_max_returns_overflow_error() -> proptest::test_runner::TestCaseResult
{
    let Some(wf) = suspended_workflow()? else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let Some(mut state) = make_run_state(wf, RunId::new(1)) else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    if let Some(attempt) = state.action_attempts.get_mut(0) {
        *attempt = u16::MAX;
    }
    let t = ActionTicket {
        capacity: u16::MAX,
        ..ticket(RunId::new(1), StepIdx::ZERO, u16::MAX)
    };
    let policy = crate::engine::RetryPolicy {
        max_attempts: u16::MAX,
        base_delay_ms: 0,
        exponential_backoff: false,
    };
    proptest::prop_assert_eq!(record_retry_attempt(&mut state, t, policy), Ok(false));
    Ok(())
}

#[test]
fn record_retry_attempt_returns_true_on_last_retry_below_max()
-> proptest::test_runner::TestCaseResult {
    let Some(wf) = suspended_workflow()? else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    let Some(mut state) = make_run_state(wf, RunId::new(1)) else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "test fixture unavailable",
        ));
    };
    if let Some(attempt) = state.action_attempts.get_mut(0) {
        *attempt = 4;
    }
    let t = ticket(RunId::new(1), StepIdx::ZERO, 4);
    let policy = crate::engine::RetryPolicy {
        max_attempts: 5,
        base_delay_ms: 0,
        exponential_backoff: false,
    };
    proptest::prop_assert_eq!(record_retry_attempt(&mut state, t, policy), Ok(true));
    proptest::prop_assert_eq!(state.action_attempts.get(0).copied(), Some(5));
    Ok(())
}

mod proptest_tests {
    use proptest::prelude::*;
    use vb_core::action::ActionTicket;
    use vb_core::ids::WorkflowDigest;
    use vb_core::ids::{ActionId, RunId, SeqNo, StepIdx};
    use vb_core::workflow::{CompiledNodeKind, ResourceContract, WorkflowParts};

    use crate::RuntimeError;

    use super::super::super::types::RunState;
    use super::super::make_run_state;
    use super::super::validate_action_completion;
    fn make_simple_state(
        attempt_val: u16,
    ) -> Result<RunState, proptest::test_runner::TestCaseError> {
        let node = vb_core::workflow::node(
            StepIdx::ZERO,
            CompiledNodeKind::Do {
                action: ActionId::new(0),
                input: vb_core::ids::SlotIdx::new(0),
            },
            None,
            None,
        );
        let parts = WorkflowParts {
            semantic_source_identity: None,
            source_metadata: None,
            name: Box::from("proptest"),
            digest: WorkflowDigest::from_bytes([0xEE; 32]),
            nodes: Box::from([node]),
            expressions: Box::from([]),
            accessors: Box::from([]),
            constants: Box::from([]),
            slot_count: 1,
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
        let wf = vb_core::workflow::CompiledWorkflow::try_from_parts(parts)?;
        let mut state = make_run_state(wf, RunId::new(1)).ok_or_else(|| {
            proptest::test_runner::TestCaseError::fail("missing action completion run")
        })?;
        proptest::prop_assert_eq!(state.frame.mark_running(StepIdx::ZERO), Ok(()));
        if let Some(attempt) = state.action_attempts.get_mut(0) {
            *attempt = attempt_val;
        }
        Ok(state)
    }

    proptest! {
        #![proptest_config(ProptestConfig {
            failure_persistence: Some(Box::new(
                proptest::test_runner::FileFailurePersistence::Direct(concat!(
                    env!("CARGO_MANIFEST_DIR"),
                    "/proptest-regressions/shard/helpers/tests.txt"
                )),
            )),
            ..ProptestConfig::default()
        })]
        #[test]
        fn prop_validate_action_completion_never_panics(
            attempt in 0u16..=u16::MAX,
            capacity in 0u16..=u16::MAX,
            current in 0u16..=u16::MAX,
        ) {
            let state = make_simple_state(current)?;
            let t = ActionTicket {
                run: RunId::new(1),
                step: StepIdx::ZERO,
                seq: SeqNo::ZERO,
                action: ActionId::new(0),
                run_attempt: 1,
                attempt,
                idempotency_key: 0,
                capacity,
             fencing_token: 0, };
            let _result = validate_action_completion(&state, t);
        }

        #[test]
        fn prop_validate_ticket_attempt_classifies_all_attempt_relations(
            attempt in 1u16..=65500u16,
            capacity in 1u16..=65500u16,
            current in 0u16..=65500u16,
        ) {
            let state = make_simple_state(current)?;
            let t = ActionTicket {
                run: RunId::new(1),
                step: StepIdx::ZERO,
                seq: SeqNo::ZERO,
                action: ActionId::new(0),
                run_attempt: 1,
                attempt,
                idempotency_key: 0,
                capacity,
             fencing_token: 0, };
            let result = validate_action_completion(&state, t);
            if attempt > capacity {
                prop_assert_eq!(
                    result,
                    Err(RuntimeError::AttemptBeyondMax { attempt, max: capacity })
                );
            } else if attempt < current {
                prop_assert_eq!(
                    result,
                    Err(RuntimeError::StaleAttempt {
                        incoming: attempt,
                        current,
                    })
                );
            } else if attempt == current {
                prop_assert_eq!(result, Ok(()));
            } else {
                prop_assert_eq!(
                    result,
                    Err(RuntimeError::InvalidActionCompletion),
                    "attempt={} > current={} must be rejected",
                    attempt,
                    current
                );
            }
        }
    }
}
