use super::*;
use vb_core::action::{ActionName, Idempotency, RetrySafety, SideEffect};
use vb_core::capability::Capability;
use vb_core::ids::{RunId, SeqNo};

#[test]
fn idempotency_key_is_deterministic() {
    let key1 = compute_idempotency_key(RunId::new(1), 1, SeqNo::new(2), ActionId::new(3));
    let key2 = compute_idempotency_key(RunId::new(1), 1, SeqNo::new(2), ActionId::new(3));
    assert_eq!(key1, key2);
}

#[test]
fn idempotency_key_differs_for_different_runs() {
    let key1 = compute_idempotency_key(RunId::new(1), 1, SeqNo::new(0), ActionId::new(0));
    let key2 = compute_idempotency_key(RunId::new(2), 1, SeqNo::new(0), ActionId::new(0));
    assert_ne!(key1, key2);
}

#[test]
fn idempotency_key_differs_for_different_seq() {
    let key1 = compute_idempotency_key(RunId::new(1), 1, SeqNo::new(0), ActionId::new(0));
    let key2 = compute_idempotency_key(RunId::new(1), 1, SeqNo::new(1), ActionId::new(0));
    assert_ne!(key1, key2);
}

#[test]
fn idempotency_key_differs_for_different_action() {
    let key1 = compute_idempotency_key(RunId::new(1), 1, SeqNo::new(0), ActionId::new(0));
    let key2 = compute_idempotency_key(RunId::new(1), 1, SeqNo::new(0), ActionId::new(1));
    assert_ne!(key1, key2);
}

#[test]
fn idempotency_key_with_zero_inputs_is_deterministic() {
    let key1 = compute_idempotency_key(RunId::new(0), 1, SeqNo::new(0), ActionId::new(0));
    let key2 = compute_idempotency_key(RunId::new(0), 1, SeqNo::new(0), ActionId::new(0));
    assert_eq!(key1, key2);
}

#[test]
fn idempotency_key_no_overlap_collision() {
    let key1 = compute_idempotency_key(RunId::new(1), 1, SeqNo::new(0x100), ActionId::new(0));
    let key2 = compute_idempotency_key(RunId::new(1), 1, SeqNo::new(0), ActionId::new(0x100));
    assert_ne!(
        key1, key2,
        "hash-based key must distinguish overlapping bit patterns"
    );
}

#[test]
fn idempotency_key_with_large_values() {
    let key1 = compute_idempotency_key(
        RunId::new(u64::MAX),
        1,
        SeqNo::new(u64::MAX),
        ActionId::new(65535),
    );
    let key2 = compute_idempotency_key(
        RunId::new(u64::MAX),
        1,
        SeqNo::new(u64::MAX),
        ActionId::new(65535),
    );
    assert_eq!(key1, key2);
}

#[test]
fn retry_check_routes_to_body_when_below_max() {
    let policy = RetryPolicy {
        max_attempts: 3,
        base_delay_ms: 0,
        exponential_backoff: false,
    };
    let target = execute_retry_check(0, policy, StepIdx::new(5), StepIdx::new(10));
    assert_eq!(target, StepIdx::new(5));
}

#[test]
fn retry_check_routes_to_body_at_max_minus_one() {
    let policy = RetryPolicy {
        max_attempts: 3,
        base_delay_ms: 0,
        exponential_backoff: false,
    };
    let target = execute_retry_check(2, policy, StepIdx::new(5), StepIdx::new(10));
    assert_eq!(target, StepIdx::new(5));
}

#[test]
fn retry_check_routes_to_exhausted_at_max() {
    let policy = RetryPolicy {
        max_attempts: 3,
        base_delay_ms: 0,
        exponential_backoff: false,
    };
    let target = execute_retry_check(3, policy, StepIdx::new(5), StepIdx::new(10));
    assert_eq!(target, StepIdx::new(10));
}

#[test]
fn retry_check_routes_to_exhausted_above_max() {
    let policy = RetryPolicy {
        max_attempts: 2,
        base_delay_ms: 0,
        exponential_backoff: false,
    };
    let target = execute_retry_check(5, policy, StepIdx::new(1), StepIdx::new(9));
    assert_eq!(target, StepIdx::new(9));
}

#[test]
fn retry_check_never_policy_always_exhausts_after_one() {
    let target = execute_retry_check(1, RetryPolicy::NEVER, StepIdx::new(3), StepIdx::new(7));
    assert_eq!(target, StepIdx::new(7));
}

#[test]
fn retry_check_default_policy_allows_two_retries() {
    let target = execute_retry_check(2, RetryPolicy::DEFAULT, StepIdx::new(1), StepIdx::new(8));
    assert_eq!(target, StepIdx::new(1));
}

#[test]
fn retry_check_default_policy_exhausts_at_three() {
    let target = execute_retry_check(3, RetryPolicy::DEFAULT, StepIdx::new(1), StepIdx::new(8));
    assert_eq!(target, StepIdx::new(8));
}

#[test]
fn error_handler_routes_to_handler_on_retryable_failure() {
    let failure = ActionFailure {
        code: ActionFailureCode::Timeout,
        retry_policy: vb_core::action::RetryPolicy::Retryable,
        taint: Taint::Clean,
        detail: None,
        encoded_len: 0,
    };
    let target = execute_error_handler(&failure, StepIdx::new(5), StepIdx::new(3));
    assert_eq!(target, StepIdx::new(5));
}

#[test]
fn error_handler_routes_to_handler_on_non_unknown_code() {
    let failure = ActionFailure {
        code: ActionFailureCode::Timeout,
        retry_policy: vb_core::action::RetryPolicy::NonRetryable,
        taint: Taint::Clean,
        detail: None,
        encoded_len: 0,
    };
    let target = execute_error_handler(&failure, StepIdx::new(8), StepIdx::new(3));
    assert_eq!(target, StepIdx::new(8));
}

#[test]
fn error_handler_routes_to_body_on_unknown_non_retryable() {
    let failure = ActionFailure {
        code: ActionFailureCode::Unknown,
        retry_policy: vb_core::action::RetryPolicy::NonRetryable,
        taint: Taint::Clean,
        detail: None,
        encoded_len: 0,
    };
    let target = execute_error_handler(&failure, StepIdx::new(8), StepIdx::new(3));
    assert_eq!(target, StepIdx::new(3));
}

#[test]
fn error_handler_routes_to_handler_on_unknown_retryable() {
    let failure = ActionFailure {
        code: ActionFailureCode::Unknown,
        retry_policy: vb_core::action::RetryPolicy::Retryable,
        taint: Taint::Clean,
        detail: None,
        encoded_len: 0,
    };
    let target = execute_error_handler(&failure, StepIdx::new(8), StepIdx::new(3));
    assert_eq!(target, StepIdx::new(8));
}

fn make_contract(id: u16) -> Result<ActionContract, proptest::test_runner::TestCaseError> {
    Ok(ActionContract {
        id: ActionId::new(id),
        name: ActionName::new("test-action")?,
        input_slot_count: 0,
        output_slot_count: 0,
        max_input_bytes: 0,
        max_output_bytes: 0,
        timeout_ms: 0,
        idempotency: Idempotency::DeterministicPure,
        side_effect: SideEffect::None,
        retry_safety: RetrySafety::Safe,
        required_capabilities: Box::new([]),
    })
}

#[test]
fn resolve_contract_returns_unknown_for_empty_registry() {
    let contracts: Vec<ActionContract> = Vec::new();
    let result = resolve_contract(ActionId::new(0), &contracts);
    assert_eq!(
        result,
        Err(RuntimeEngineError::Action(ActionError::UnknownAction {
            action: ActionId::new(0),
        }))
    );
}

#[test]
fn resolve_contract_finds_matching_contract_by_index_and_id()
-> proptest::test_runner::TestCaseResult {
    let contracts = vec![make_contract(0)?, make_contract(1)?, make_contract(2)?];
    let result = resolve_contract(ActionId::new(1), &contracts);
    match result {
        Ok(contract) => proptest::prop_assert_eq!(contract.id, ActionId::new(1)),
        Err(e) => {
            let msg = format!("expected Ok, got {e:?}");
            return Err(proptest::test_runner::TestCaseError::fail(msg));
        }
    }
    Ok(())
}

#[test]
fn resolve_contract_rejects_id_mismatch() -> proptest::test_runner::TestCaseResult {
    let contracts = vec![make_contract(0)?];
    let action = ActionId::new(99);
    proptest::prop_assert_eq!(
        resolve_contract(action, &contracts),
        Err(RuntimeEngineError::Action(ActionError::UnknownAction {
            action
        }))
    );
    Ok(())
}

#[test]
fn resolve_contract_rejects_when_index_matches_but_id_differs()
-> proptest::test_runner::TestCaseResult {
    let mut c = make_contract(5)?;
    c.id = ActionId::new(5);
    let contracts = vec![c];
    let action = ActionId::new(0);
    proptest::prop_assert_eq!(
        resolve_contract(action, &contracts),
        Err(RuntimeEngineError::Action(ActionError::UnknownAction {
            action
        }))
    );
    Ok(())
}

#[test]
fn resolve_contract_returns_first_contract() -> proptest::test_runner::TestCaseResult {
    let contracts = vec![make_contract(0)?];
    let expected = make_contract(0)?;
    proptest::prop_assert_eq!(
        resolve_contract(ActionId::new(0), &contracts),
        Ok(&expected)
    );
    Ok(())
}

#[test]
fn resolve_contract_returns_last_contract() -> proptest::test_runner::TestCaseResult {
    let contracts = vec![make_contract(0)?, make_contract(1)?, make_contract(2)?];
    let expected = make_contract(2)?;
    proptest::prop_assert_eq!(
        resolve_contract(ActionId::new(2), &contracts),
        Ok(&expected)
    );
    Ok(())
}

fn make_contract_with_capability(
    action_id: ActionId,
    cap: Capability,
) -> Result<ActionContract, proptest::test_runner::TestCaseError> {
    Ok(ActionContract {
        id: action_id,
        name: ActionName::new("test-action")?,
        input_slot_count: 1,
        output_slot_count: 1,
        max_input_bytes: 1024,
        max_output_bytes: 1024,
        timeout_ms: 5000,
        idempotency: Idempotency::DeterministicPure,
        side_effect: SideEffect::None,
        retry_safety: RetrySafety::Safe,
        required_capabilities: Box::new([cap]),
    })
}

#[test]
fn execute_do_returns_capability_denied_when_required_capability_not_granted()
-> proptest::test_runner::TestCaseResult {
    let mut run = RunFrame::new(RunId::new(1), StepIdx::new(0), 4, 2)?;
    proptest::prop_assert_eq!(
        run.write_slot(SlotIdx::new(0), vb_core::value::SlotValue::I64(0)),
        Ok(())
    );
    let action = ActionId::new(0);
    let required_cap = Capability::new("secrets".into(), action);
    let contract = make_contract_with_capability(action, required_cap)?;
    let granted = CapabilitySet::empty();

    let result = execute_do(
        &run,
        StepIdx::new(0),
        action,
        SlotIdx::new(0),
        SeqNo::new(1),
        &contract,
        &[contract.clone()],
        &granted,
        RetryPolicy::NEVER,
        1,
    );

    proptest::prop_assert_eq!(
        result,
        Err(RuntimeEngineError::Core(EngineError::CapabilityDenied {
            action,
            required: Capability::new("secrets".into(), action),
            granted,
        }))
    );
    Ok(())
}

#[test]
fn execute_do_succeeds_when_required_capability_is_granted() -> proptest::test_runner::TestCaseResult
{
    let mut run = RunFrame::new(RunId::new(1), StepIdx::new(0), 4, 2)?;
    proptest::prop_assert_eq!(
        run.write_slot(SlotIdx::new(0), vb_core::value::SlotValue::I64(0)),
        Ok(())
    );
    let action = ActionId::new(0);
    let required_cap = Capability::new("secrets".into(), action);
    let contract = make_contract_with_capability(action, required_cap)?;
    let granted = CapabilitySet::from_grants(Box::new([Capability::new("secrets".into(), action)]));

    let result = execute_do(
        &run,
        StepIdx::new(0),
        action,
        SlotIdx::new(0),
        SeqNo::new(1),
        &contract,
        &[contract.clone()],
        &granted,
        RetryPolicy::DEFAULT,
        1,
    );

    let seq = SeqNo::new(1);
    proptest::prop_assert_eq!(
        result,
        Ok(RuntimeSignal::AwaitingAction(ActionTicket {
            run: run.run_id(),
            step: StepIdx::ZERO,
            seq,
            action,
            run_attempt: 1,
            attempt: 1,
            idempotency_key: vb_core::action::compute_step_action_key(
                run.run_id(),
                1,
                StepIdx::ZERO,
                seq,
                action
            ),
            capacity: RetryPolicy::DEFAULT.max_attempts,
            fencing_token: 0,
        }))
    );
    Ok(())
}

#[test]
fn resume_retries_when_attempt_below_capacity() -> proptest::test_runner::TestCaseResult {
    let ticket = ActionTicket {
        run: RunId::new(1),
        step: StepIdx::new(0),
        seq: SeqNo::new(1),
        action: ActionId::new(5),
        run_attempt: 1,
        attempt: 1,
        idempotency_key: 0,
        capacity: 3,
        fencing_token: 0,
    };
    let failure = ActionFailure {
        code: ActionFailureCode::Timeout,
        retry_policy: vb_core::action::RetryPolicy::Retryable,
        taint: Taint::Clean,
        detail: None,
        encoded_len: 0,
    };
    let outcome = ActionOutcome::Failed(failure);
    let result = resume_action_outcome(&ticket, outcome, &make_contract(ticket.action.get())?);
    match result {
        Ok(RuntimeSignal::AwaitingAction(retry)) => {
            proptest::prop_assert_eq!(retry.attempt, 2);
            proptest::prop_assert_eq!(retry.capacity, 3);
        }
        other => {
            let msg = format!("expected AwaitingAction, got {other:?}");
            return Err(proptest::test_runner::TestCaseError::fail(msg));
        }
    }
    Ok(())
}

#[test]
fn resume_returns_retry_exhausted_when_capacity_reached() -> proptest::test_runner::TestCaseResult {
    let ticket = ActionTicket {
        run: RunId::new(1),
        step: StepIdx::new(0),
        seq: SeqNo::new(1),
        action: ActionId::new(5),
        run_attempt: 1,
        attempt: 3,
        idempotency_key: 0,
        capacity: 3,
        fencing_token: 0,
    };
    let failure = ActionFailure {
        code: ActionFailureCode::Timeout,
        retry_policy: vb_core::action::RetryPolicy::Retryable,
        taint: Taint::Clean,
        detail: None,
        encoded_len: 0,
    };
    let outcome = ActionOutcome::Failed(failure);
    let result = resume_action_outcome(&ticket, outcome, &make_contract(ticket.action.get())?);
    match result {
        Err(RuntimeEngineError::RetryExhausted { action, attempts }) => {
            proptest::prop_assert_eq!(action, ActionId::new(5));
            proptest::prop_assert_eq!(attempts, 3);
        }
        other => {
            let msg = format!("expected RetryExhausted, got {other:?}");
            return Err(proptest::test_runner::TestCaseError::fail(msg));
        }
    }
    Ok(())
}

#[test]
fn resume_capacity_one_never_retries() -> proptest::test_runner::TestCaseResult {
    let ticket = ActionTicket {
        run: RunId::new(1),
        step: StepIdx::new(0),
        seq: SeqNo::new(1),
        action: ActionId::new(5),
        run_attempt: 1,
        attempt: 1,
        idempotency_key: 0,
        capacity: 1,
        fencing_token: 0,
    };
    let failure = ActionFailure {
        code: ActionFailureCode::Timeout,
        retry_policy: vb_core::action::RetryPolicy::Retryable,
        taint: Taint::Clean,
        detail: None,
        encoded_len: 0,
    };
    let outcome = ActionOutcome::Failed(failure);
    let result = resume_action_outcome(&ticket, outcome, &make_contract(ticket.action.get())?);
    proptest::prop_assert!(
        matches!(result, Err(RuntimeEngineError::RetryExhausted { .. })),
        "capacity=1 must reject retry: {result:?}"
    );
    Ok(())
}

#[test]
fn execute_do_denies_when_only_subset_of_required_capabilities_granted()
-> proptest::test_runner::TestCaseResult {
    let mut run = RunFrame::new(RunId::new(1), StepIdx::new(0), 4, 2)?;
    run.write_slot(SlotIdx::new(0), vb_core::value::SlotValue::I64(0))?;
    let action = ActionId::new(0);
    let cap_a = Capability::new("net:read".into(), action);
    let cap_b = Capability::new("net:write".into(), action);
    let mut contract = make_contract_with_capability(action, cap_a.clone())?;
    contract.required_capabilities = Box::new([cap_a.clone(), cap_b.clone()]);
    let partial_grants = CapabilitySet::from_grants(Box::new([cap_a]));

    let result = execute_do(
        &run,
        StepIdx::new(0),
        action,
        SlotIdx::new(0),
        SeqNo::new(1),
        &contract,
        &[contract.clone()],
        &partial_grants,
        RetryPolicy::NEVER,
        1,
    );
    proptest::prop_assert!(
        matches!(
            result,
            Err(RuntimeEngineError::Core(
                EngineError::CapabilityDenied {
                    action: denied_action,
                    required,
                    ..
                }
            )) if denied_action == action && required == cap_b
        ),
        "assertion failed: {}",
        stringify!(matches!(
            result,
            Err(RuntimeEngineError::Core(
                EngineError::CapabilityDenied {
                    action: denied_action,
                    required,
                    ..
                }
            )) if denied_action == action && required == cap_b
        ))
    );
    Ok(())
}
