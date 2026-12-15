use super::*;
use vb_core::action::{ActionFailureCode, RetryPolicy as VbRetryPolicy};
use vb_core::value::Taint;

fn fresh_frame() -> Result<RunFrame, proptest::test_runner::TestCaseError> {
    Ok(crate::test_harness::fresh_frame(8, 8)?)
}

#[test]
fn retry_policy_new_succeeds_with_valid_params() -> proptest::test_runner::TestCaseResult {
    let policy = RetryPolicy::new(3, 100, 2, DelayStrategy::ExponentialBackoff);
    proptest::prop_assert!(policy.is_ok());
    let policy =
        policy.map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
    proptest::prop_assert_eq!(policy.max_attempts(), 3);
    proptest::prop_assert_eq!(policy.delay_ms(), 100);
    proptest::prop_assert_eq!(policy.backoff_multiplier(), 2);
    proptest::prop_assert_eq!(policy.strategy(), DelayStrategy::ExponentialBackoff);
    Ok(())
}

#[test]
fn retry_policy_new_rejects_zero_max_attempts() {
    let result = RetryPolicy::new(0, 100, 2, DelayStrategy::Fixed);
    assert_eq!(result, Err(RetryPolicyError::ZeroMaxAttempts));
}

#[test]
fn retry_policy_new_rejects_zero_backoff_multiplier() {
    let result = RetryPolicy::new(3, 100, 0, DelayStrategy::Fixed);
    assert_eq!(result, Err(RetryPolicyError::ZeroBackoffMultiplier));
}

#[test]
fn retry_policy_no_retry_has_single_attempt() {
    let policy = RetryPolicy::no_retry();
    assert_eq!(policy.max_attempts(), 1);
    assert_eq!(policy.delay_ms(), 0);
    assert_eq!(policy.strategy(), DelayStrategy::None);
}

#[test]
fn retry_policy_default_is_three_attempts_fixed() {
    let policy = RetryPolicy::default();
    assert_eq!(policy.max_attempts(), 3);
    assert_eq!(policy.delay_ms(), 100);
    assert_eq!(policy.strategy(), DelayStrategy::Fixed);
}

#[test]
fn retry_policy_default_policy_matches_default_trait() {
    let trait_default = RetryPolicy::default();
    let method_default = RetryPolicy::default_policy();
    assert_eq!(trait_default, method_default);
}

#[test]
fn retry_policy_new_with_max_u16_attempts() -> proptest::test_runner::TestCaseResult {
    let policy = RetryPolicy::new(u16::MAX, 1000, 1, DelayStrategy::None);
    proptest::prop_assert!(policy.is_ok());
    proptest::prop_assert_eq!(
        policy
            .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?
            .max_attempts(),
        u16::MAX
    );
    Ok(())
}

#[test]
fn retry_state_from_policy_initializes_correctly() -> proptest::test_runner::TestCaseResult {
    let policy = RetryPolicy::new(5, 100, 1, DelayStrategy::Fixed)
        .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
    let state = RetryState::from_policy(&policy);
    proptest::prop_assert_eq!(state.current_attempt(), 1);
    proptest::prop_assert_eq!(state.remaining(), 5);
    proptest::prop_assert_eq!(state.current_delay_ms(), 0);
    proptest::prop_assert!(!state.is_exhausted());
    Ok(())
}

#[test]
fn retry_state_is_exhausted_when_remaining_zero() {
    let state = RetryState {
        current_attempt: 3,
        remaining: 0,
        current_delay_ms: 100,
    };
    assert!(state.is_exhausted());
}

#[test]
fn retry_state_is_not_exhausted_when_remaining_nonzero() {
    let state = RetryState {
        current_attempt: 1,
        remaining: 2,
        current_delay_ms: 0,
    };
    assert!(!state.is_exhausted());
}

#[test]
fn retry_state_encode_decode_roundtrip() -> proptest::test_runner::TestCaseResult {
    let state = RetryState {
        current_attempt: 2,
        remaining: 3,
        current_delay_ms: 200,
    };
    let packed = state
        .encode()
        .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
    let decoded = RetryState::decode(packed)
        .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
    proptest::prop_assert_eq!(decoded.current_attempt(), 2);
    proptest::prop_assert_eq!(decoded.remaining(), 3);
    proptest::prop_assert_eq!(decoded.current_delay_ms(), 200);
    Ok(())
}

#[test]
fn retry_state_encode_decode_max_values() -> proptest::test_runner::TestCaseResult {
    let state = RetryState {
        current_attempt: u16::MAX,
        remaining: u16::MAX,
        current_delay_ms: u32::MAX,
    };
    let packed = state
        .encode()
        .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
    let decoded = RetryState::decode(packed)
        .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
    proptest::prop_assert_eq!(decoded.current_attempt(), u16::MAX);
    proptest::prop_assert_eq!(decoded.remaining(), u16::MAX);
    proptest::prop_assert_eq!(decoded.current_delay_ms(), u32::MAX);
    Ok(())
}

#[test]
fn ut_retrystate_encoding_roundtrips() -> proptest::test_runner::TestCaseResult {
    let state = RetryState {
        current_attempt: 3,
        remaining: 4,
        current_delay_ms: 500,
    };
    let packed = state
        .encode()
        .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
    let decoded = RetryState::decode(packed)
        .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
    proptest::prop_assert_eq!(decoded.current_attempt(), state.current_attempt);
    proptest::prop_assert_eq!(decoded.remaining(), state.remaining);
    proptest::prop_assert_eq!(decoded.current_delay_ms(), state.current_delay_ms);
    Ok(())
}

#[test]
fn ut_retrystate_invariant_holds_for_active_state() -> proptest::test_runner::TestCaseResult {
    let max_attempts: u16 = 5;
    let state = RetryState {
        current_attempt: 2,
        remaining: 3,
        current_delay_ms: 100,
    };
    let packed = state
        .encode()
        .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
    let decoded = RetryState::decode(packed)
        .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
    let total_attempts = decoded.current_attempt() + decoded.remaining();
    let max_live_attempts = max_attempts + 1;
    proptest::prop_assert!(
        total_attempts <= max_live_attempts,
        "current_attempt({}) + remaining({}) = {} must be <= max_attempts({}) + 1 = {}",
        decoded.current_attempt(),
        decoded.remaining(),
        total_attempts,
        max_attempts,
        max_live_attempts
    );
    Ok(())
}

#[test]
fn ut_retrystate_invariant_holds_for_zero_state() -> proptest::test_runner::TestCaseResult {
    let max_attempts: u16 = 5;
    let state = RetryState {
        current_attempt: 0,
        remaining: 0,
        current_delay_ms: 0,
    };
    let packed = state
        .encode()
        .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
    let decoded = RetryState::decode(packed)
        .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
    proptest::prop_assert_eq!(decoded.current_attempt(), 0);
    proptest::prop_assert_eq!(decoded.remaining(), 0);
    proptest::prop_assert_eq!(decoded.current_delay_ms(), 0);
    let total_attempts = decoded.current_attempt() + decoded.remaining();
    let max_live_attempts = max_attempts + 1;
    proptest::prop_assert!(
        total_attempts <= max_live_attempts,
        "zero state: current_attempt({}) + remaining({}) = {} must be <= max_attempts({}) + 1 = {}",
        decoded.current_attempt(),
        decoded.remaining(),
        total_attempts,
        max_attempts,
        max_live_attempts
    );
    Ok(())
}

#[test]
fn retry_state_decode_rejects_negative_with_zero_attempt_nonzero_remaining() {
    let packed: i64 = 0x0000_0001_0000_0005;
    let result = RetryState::decode(packed);
    assert_eq!(result, Err(RetryPolicyError::InvalidRetryState));
}

#[test]
fn retry_state_decode_rejects_zero_attempt_with_nonzero_remaining() {
    let packed: i64 = 0x0000_0000_0000_0001;
    let result = RetryState::decode(packed);
    assert_eq!(result, Err(RetryPolicyError::InvalidRetryState));
}

#[test]
fn retry_state_write_read_slot_roundtrip() -> proptest::test_runner::TestCaseResult {
    let mut frame = fresh_frame()?;
    let slot = SlotIdx::new(0);
    let state = RetryState {
        current_attempt: 1,
        remaining: 5,
        current_delay_ms: 0,
    };
    let write_result = state.write_to_slot(&mut frame, slot);
    proptest::prop_assert!(write_result.is_ok());
    let read_state = RetryState::read_from_slot(&frame, slot)
        .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
    proptest::prop_assert_eq!(read_state.current_attempt(), 1);
    proptest::prop_assert_eq!(read_state.remaining(), 5);
    proptest::prop_assert_eq!(read_state.current_delay_ms(), 0);
    Ok(())
}

#[test]
fn retry_state_read_from_slot_rejects_non_i64() -> proptest::test_runner::TestCaseResult {
    let mut frame = fresh_frame()?;
    let slot = SlotIdx::new(0);
    frame.write_slot(slot, SlotValue::Bool(true))?;
    let result = RetryState::read_from_slot(&frame, slot);
    proptest::prop_assert_eq!(
        result,
        Err(RetryPolicyError::InvalidRetrySlotType {
            expected: "number",
            found: "boolean",
        })
    );
    Ok(())
}

#[test]
fn is_failure_retriable_safe_and_retryable() {
    let failure = ActionFailure {
        code: ActionFailureCode::Timeout,
        retry_policy: VbRetryPolicy::Retryable,
        taint: Taint::Clean,
        detail: None,
        encoded_len: 0,
    };
    assert!(is_failure_retriable(&failure, RetrySafety::Safe));
}

#[test]
fn is_failure_retriable_safe_but_not_retryable() {
    let failure = ActionFailure {
        code: ActionFailureCode::Rejected,
        retry_policy: VbRetryPolicy::NonRetryable,
        taint: Taint::Clean,
        detail: None,
        encoded_len: 0,
    };
    assert!(!is_failure_retriable(&failure, RetrySafety::Safe));
}

#[test]
fn is_failure_retriable_unsafe_always_false() {
    let failure = ActionFailure {
        code: ActionFailureCode::Timeout,
        retry_policy: VbRetryPolicy::Retryable,
        taint: Taint::Clean,
        detail: None,
        encoded_len: 0,
    };
    assert!(!is_failure_retriable(&failure, RetrySafety::Unsafe));
}

#[test]
fn is_failure_retriable_key_required_and_retryable() {
    let failure = ActionFailure {
        code: ActionFailureCode::RateLimited,
        retry_policy: VbRetryPolicy::Retryable,
        taint: Taint::Clean,
        detail: None,
        encoded_len: 0,
    };
    assert!(is_failure_retriable(&failure, RetrySafety::KeyRequired));
}

#[test]
fn is_failure_retriable_key_required_but_not_retryable() {
    let failure = ActionFailure {
        code: ActionFailureCode::PermissionDenied,
        retry_policy: VbRetryPolicy::NonRetryable,
        taint: Taint::Clean,
        detail: None,
        encoded_len: 0,
    };
    assert!(!is_failure_retriable(&failure, RetrySafety::KeyRequired));
}

#[test]
fn compute_delay_none_is_zero() -> proptest::test_runner::TestCaseResult {
    let policy = RetryPolicy::new(3, 100, 1, DelayStrategy::None)
        .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
    proptest::prop_assert_eq!(compute_delay(&policy, 1), 0);
    proptest::prop_assert_eq!(compute_delay(&policy, 5), 0);
    Ok(())
}

#[test]
fn compute_delay_fixed_is_constant() -> proptest::test_runner::TestCaseResult {
    let policy = RetryPolicy::new(3, 250, 1, DelayStrategy::Fixed)
        .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
    proptest::prop_assert_eq!(compute_delay(&policy, 1), 250);
    proptest::prop_assert_eq!(compute_delay(&policy, 2), 250);
    proptest::prop_assert_eq!(compute_delay(&policy, 3), 250);
    Ok(())
}

#[test]
fn compute_delay_exponential_backoff_doubles() -> proptest::test_runner::TestCaseResult {
    let policy = RetryPolicy::new(5, 100, 2, DelayStrategy::ExponentialBackoff)
        .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
    proptest::prop_assert_eq!(compute_delay(&policy, 1), 100);
    proptest::prop_assert_eq!(compute_delay(&policy, 2), 200);
    proptest::prop_assert_eq!(compute_delay(&policy, 3), 400);
    proptest::prop_assert_eq!(compute_delay(&policy, 4), 800);
    Ok(())
}

#[test]
fn compute_delay_exponential_backoff_with_multiplier_3() -> proptest::test_runner::TestCaseResult {
    let policy = RetryPolicy::new(4, 50, 3, DelayStrategy::ExponentialBackoff)
        .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
    proptest::prop_assert_eq!(compute_delay(&policy, 1), 50);
    proptest::prop_assert_eq!(compute_delay(&policy, 2), 150);
    proptest::prop_assert_eq!(compute_delay(&policy, 3), 450);
    Ok(())
}

#[test]
fn compute_delay_exponential_saturates_at_u32_max() -> proptest::test_runner::TestCaseResult {
    let policy = RetryPolicy::new(100, u32::MAX, 2, DelayStrategy::ExponentialBackoff)
        .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
    let delay = compute_delay(&policy, 1);
    proptest::prop_assert_eq!(delay, u32::MAX);
    Ok(())
}

#[test]
fn evaluate_retry_retriable_with_remaining_attempts() -> proptest::test_runner::TestCaseResult {
    let policy = RetryPolicy::new(3, 100, 1, DelayStrategy::Fixed)
        .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
    let state = RetryState {
        current_attempt: 1,
        remaining: 2,
        current_delay_ms: 0,
    };
    let failure = ActionFailure {
        code: ActionFailureCode::Timeout,
        retry_policy: VbRetryPolicy::Retryable,
        taint: Taint::Clean,
        detail: None,
        encoded_len: 0,
    };
    let decision = evaluate_retry(&state, &policy, &failure, RetrySafety::Safe);
    match decision {
        RetryDecision::Retry { state, delay_ms } => {
            proptest::prop_assert_eq!(state.current_attempt(), 2);
            proptest::prop_assert_eq!(state.remaining(), 1);
            proptest::prop_assert_eq!(delay_ms, 100);
        }
        other => {
            proptest::prop_assert_eq!(
                other,
                RetryDecision::Retry {
                    state: RetryState {
                        current_attempt: 2,
                        remaining: 1,
                        current_delay_ms: 100,
                    },
                    delay_ms: 100,
                }
            );
        }
    }
    Ok(())
}

#[test]
fn evaluate_retry_exhausted_when_remaining_zero() -> proptest::test_runner::TestCaseResult {
    let policy = RetryPolicy::new(3, 100, 1, DelayStrategy::Fixed)
        .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
    let state = RetryState {
        current_attempt: 3,
        remaining: 0,
        current_delay_ms: 100,
    };
    let failure = ActionFailure {
        code: ActionFailureCode::Timeout,
        retry_policy: VbRetryPolicy::Retryable,
        taint: Taint::Clean,
        detail: None,
        encoded_len: 0,
    };
    let decision = evaluate_retry(&state, &policy, &failure, RetrySafety::Safe);
    proptest::prop_assert_eq!(decision, RetryDecision::Exhausted { max_attempts: 3 });
    Ok(())
}

#[test]
fn evaluate_retry_not_retriable_unsafe() -> proptest::test_runner::TestCaseResult {
    let policy = RetryPolicy::new(3, 100, 1, DelayStrategy::Fixed)
        .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
    let state = RetryState {
        current_attempt: 1,
        remaining: 2,
        current_delay_ms: 0,
    };
    let failure = ActionFailure {
        code: ActionFailureCode::Timeout,
        retry_policy: VbRetryPolicy::Retryable,
        taint: Taint::Clean,
        detail: None,
        encoded_len: 0,
    };
    let decision = evaluate_retry(&state, &policy, &failure, RetrySafety::Unsafe);
    proptest::prop_assert_eq!(decision, RetryDecision::NotRetriable);
    Ok(())
}

#[test]
fn evaluate_retry_not_retriable_failure_flag_false() -> proptest::test_runner::TestCaseResult {
    let policy = RetryPolicy::new(3, 100, 1, DelayStrategy::Fixed)
        .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
    let state = RetryState {
        current_attempt: 1,
        remaining: 2,
        current_delay_ms: 0,
    };
    let failure = ActionFailure {
        code: ActionFailureCode::PermissionDenied,
        retry_policy: VbRetryPolicy::NonRetryable,
        taint: Taint::Clean,
        detail: None,
        encoded_len: 0,
    };
    let decision = evaluate_retry(&state, &policy, &failure, RetrySafety::Safe);
    proptest::prop_assert_eq!(decision, RetryDecision::NotRetriable);
    Ok(())
}

#[test]
fn evaluate_retry_full_cycle_three_attempts() -> proptest::test_runner::TestCaseResult {
    let policy = RetryPolicy::new(3, 100, 1, DelayStrategy::Fixed)
        .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
    let failure = ActionFailure {
        code: ActionFailureCode::Timeout,
        retry_policy: VbRetryPolicy::Retryable,
        taint: Taint::Clean,
        detail: None,
        encoded_len: 0,
    };

    let state1 = RetryState::from_policy(&policy);
    proptest::prop_assert_eq!(state1.current_attempt(), 1);
    proptest::prop_assert_eq!(state1.remaining(), 3);
    let decision1 = evaluate_retry(&state1, &policy, &failure, RetrySafety::Safe);
    match decision1 {
        RetryDecision::Retry { state, delay_ms } => {
            proptest::prop_assert_eq!(state.current_attempt(), 2);
            proptest::prop_assert_eq!(state.remaining(), 2);
            proptest::prop_assert_eq!(delay_ms, 100);
        }
        other => {
            proptest::prop_assert_eq!(
                other,
                RetryDecision::Retry {
                    state: RetryState {
                        current_attempt: 2,
                        remaining: 2,
                        current_delay_ms: 100,
                    },
                    delay_ms: 100,
                }
            );
        }
    }

    let state2 = RetryState {
        current_attempt: 2,
        remaining: 2,
        current_delay_ms: 100,
    };
    let decision2 = evaluate_retry(&state2, &policy, &failure, RetrySafety::Safe);
    match decision2 {
        RetryDecision::Retry { state, delay_ms } => {
            proptest::prop_assert_eq!(state.current_attempt(), 3);
            proptest::prop_assert_eq!(state.remaining(), 1);
            proptest::prop_assert_eq!(delay_ms, 100);
        }
        other => {
            proptest::prop_assert_eq!(
                other,
                RetryDecision::Retry {
                    state: RetryState {
                        current_attempt: 3,
                        remaining: 1,
                        current_delay_ms: 100,
                    },
                    delay_ms: 100,
                }
            );
        }
    }

    let state3 = RetryState {
        current_attempt: 3,
        remaining: 1,
        current_delay_ms: 100,
    };
    let decision3 = evaluate_retry(&state3, &policy, &failure, RetrySafety::Safe);
    match decision3 {
        RetryDecision::Retry { state, delay_ms } => {
            proptest::prop_assert_eq!(state.current_attempt(), 4);
            proptest::prop_assert_eq!(state.remaining(), 0);
            proptest::prop_assert_eq!(delay_ms, 100);
        }
        other => {
            proptest::prop_assert_eq!(
                other,
                RetryDecision::Retry {
                    state: RetryState {
                        current_attempt: 4,
                        remaining: 0,
                        current_delay_ms: 100,
                    },
                    delay_ms: 100,
                }
            );
        }
    }

    let state4 = RetryState {
        current_attempt: 4,
        remaining: 0,
        current_delay_ms: 100,
    };
    let decision4 = evaluate_retry(&state4, &policy, &failure, RetrySafety::Safe);
    proptest::prop_assert_eq!(decision4, RetryDecision::Exhausted { max_attempts: 3 });
    Ok(())
}

#[test]
fn evaluate_retry_exponential_backoff_increments_delay() -> proptest::test_runner::TestCaseResult {
    let policy = RetryPolicy::new(4, 100, 2, DelayStrategy::ExponentialBackoff)
        .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
    let failure = ActionFailure {
        code: ActionFailureCode::ExternalUnavailable,
        retry_policy: VbRetryPolicy::Retryable,
        taint: Taint::Clean,
        detail: None,
        encoded_len: 0,
    };

    let state1 = RetryState::from_policy(&policy);
    let decision1 = evaluate_retry(&state1, &policy, &failure, RetrySafety::Safe);
    match decision1 {
        RetryDecision::Retry { state, delay_ms } => {
            proptest::prop_assert_eq!(delay_ms, 100);
            proptest::prop_assert_eq!(state.current_delay_ms(), 100);
            let decision2 = evaluate_retry(&state, &policy, &failure, RetrySafety::Safe);
            match decision2 {
                RetryDecision::Retry { delay_ms, .. } => {
                    proptest::prop_assert_eq!(delay_ms, 200);
                }
                other => {
                    proptest::prop_assert_eq!(
                        other,
                        RetryDecision::Retry {
                            state: RetryState {
                                current_attempt: 3,
                                remaining: 2,
                                current_delay_ms: 200,
                            },
                            delay_ms: 200,
                        }
                    );
                }
            }
        }
        other => {
            proptest::prop_assert_eq!(
                other,
                RetryDecision::Retry {
                    state: RetryState {
                        current_attempt: 2,
                        remaining: 3,
                        current_delay_ms: 100,
                    },
                    delay_ms: 100,
                }
            );
        }
    }
    Ok(())
}

#[test]
fn evaluate_retry_non_retryable_failure_rejected_even_with_many_attempts()
-> proptest::test_runner::TestCaseResult {
    let policy = RetryPolicy::new(100, 1000, 2, DelayStrategy::ExponentialBackoff)
        .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
    let state = RetryState {
        current_attempt: 1,
        remaining: 99,
        current_delay_ms: 0,
    };
    let failure = ActionFailure {
        code: ActionFailureCode::Rejected,
        retry_policy: VbRetryPolicy::NonRetryable,
        taint: Taint::Clean,
        detail: None,
        encoded_len: 0,
    };
    let decision = evaluate_retry(&state, &policy, &failure, RetrySafety::Safe);
    proptest::prop_assert_eq!(decision, RetryDecision::NotRetriable);
    Ok(())
}

#[test]
fn evaluate_retry_unsafe_safety_rejects_retryable_failure() -> proptest::test_runner::TestCaseResult
{
    let policy = RetryPolicy::new(10, 100, 1, DelayStrategy::Fixed)
        .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
    let state = RetryState {
        current_attempt: 1,
        remaining: 9,
        current_delay_ms: 0,
    };
    let failure = ActionFailure {
        code: ActionFailureCode::Timeout,
        retry_policy: VbRetryPolicy::Retryable,
        taint: Taint::Clean,
        detail: None,
        encoded_len: 0,
    };
    let decision = evaluate_retry(&state, &policy, &failure, RetrySafety::Unsafe);
    proptest::prop_assert_eq!(decision, RetryDecision::NotRetriable);
    Ok(())
}

#[test]
fn exhaustion_error_produces_repeat_exhausted() {
    let error = exhaustion_error(5);
    assert_eq!(error, CoreError::RepeatExhausted { max: 5 });
}

#[test]
fn retry_start_writes_initial_state() -> proptest::test_runner::TestCaseResult {
    let mut frame = fresh_frame()?;
    let slot = SlotIdx::new(0);
    let policy = RetryPolicy::new(3, 100, 1, DelayStrategy::Fixed)
        .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
    let result = retry_start(&mut frame, &policy, slot);
    proptest::prop_assert!(result.is_ok());
    let state = RetryState::read_from_slot(&frame, slot)
        .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
    proptest::prop_assert_eq!(state.current_attempt(), 1);
    proptest::prop_assert_eq!(state.remaining(), 3);
    proptest::prop_assert_eq!(state.current_delay_ms(), 0);
    Ok(())
}

#[test]
fn retry_on_failure_writes_updated_state_on_retry() -> proptest::test_runner::TestCaseResult {
    let mut frame = fresh_frame()?;
    let slot = SlotIdx::new(0);
    let policy = RetryPolicy::new(3, 100, 1, DelayStrategy::Fixed)
        .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
    retry_start(&mut frame, &policy, slot)
        .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;

    let failure = ActionFailure {
        code: ActionFailureCode::Timeout,
        retry_policy: VbRetryPolicy::Retryable,
        taint: Taint::Clean,
        detail: None,
        encoded_len: 0,
    };
    let decision = retry_on_failure(&mut frame, slot, &policy, &failure, RetrySafety::Safe)
        .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
    match decision {
        RetryDecision::Retry { state, delay_ms } => {
            proptest::prop_assert_eq!(state.current_attempt(), 2);
            proptest::prop_assert_eq!(state.remaining(), 2);
            proptest::prop_assert_eq!(delay_ms, 100);
        }
        other => {
            proptest::prop_assert_eq!(
                other,
                RetryDecision::Retry {
                    state: RetryState {
                        current_attempt: 2,
                        remaining: 2,
                        current_delay_ms: 100,
                    },
                    delay_ms: 100,
                }
            );
        }
    }

    let read_state = RetryState::read_from_slot(&frame, slot)
        .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
    proptest::prop_assert_eq!(read_state.current_attempt(), 2);
    proptest::prop_assert_eq!(read_state.remaining(), 2);
    proptest::prop_assert_eq!(read_state.current_delay_ms(), 100);
    Ok(())
}

#[test]
fn retry_on_failure_does_not_modify_slot_on_exhaustion() -> proptest::test_runner::TestCaseResult {
    let mut frame = fresh_frame()?;
    let slot = SlotIdx::new(0);
    let policy = RetryPolicy::new(1, 100, 1, DelayStrategy::Fixed)
        .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
    retry_start(&mut frame, &policy, slot)
        .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;

    let failure = ActionFailure {
        code: ActionFailureCode::Timeout,
        retry_policy: VbRetryPolicy::Retryable,
        taint: Taint::Clean,
        detail: None,
        encoded_len: 0,
    };
    let decision = retry_on_failure(&mut frame, slot, &policy, &failure, RetrySafety::Safe)
        .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
    match decision {
        RetryDecision::Retry { state, .. } => {
            proptest::prop_assert_eq!(state.remaining(), 0);
        }
        other => {
            proptest::prop_assert_eq!(
                other,
                RetryDecision::Retry {
                    state: RetryState {
                        current_attempt: 2,
                        remaining: 0,
                        current_delay_ms: 100,
                    },
                    delay_ms: 100,
                }
            );
        }
    }

    let decision2 = retry_on_failure(&mut frame, slot, &policy, &failure, RetrySafety::Safe)
        .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
    proptest::prop_assert_eq!(decision2, RetryDecision::Exhausted { max_attempts: 1 });
    Ok(())
}

#[test]
fn retry_on_failure_does_not_modify_slot_on_not_retriable() -> proptest::test_runner::TestCaseResult
{
    let mut frame = fresh_frame()?;
    let slot = SlotIdx::new(0);
    let policy = RetryPolicy::new(3, 100, 1, DelayStrategy::Fixed)
        .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
    retry_start(&mut frame, &policy, slot)
        .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;

    let failure = ActionFailure {
        code: ActionFailureCode::PermissionDenied,
        retry_policy: VbRetryPolicy::NonRetryable,
        taint: Taint::Clean,
        detail: None,
        encoded_len: 0,
    };
    let decision = retry_on_failure(&mut frame, slot, &policy, &failure, RetrySafety::Safe)
        .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
    proptest::prop_assert_eq!(decision, RetryDecision::NotRetriable);

    let read_state = RetryState::read_from_slot(&frame, slot)
        .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
    proptest::prop_assert_eq!(read_state.current_attempt(), 1);
    proptest::prop_assert_eq!(read_state.remaining(), 3);
    Ok(())
}

#[test]
fn no_retry_policy_exhausts_after_first_failure() {
    let policy = RetryPolicy::no_retry();
    let state = RetryState::from_policy(&policy);
    assert_eq!(state.current_attempt(), 1);
    assert_eq!(state.remaining(), 1);

    let failure = ActionFailure {
        code: ActionFailureCode::Timeout,
        retry_policy: VbRetryPolicy::Retryable,
        taint: Taint::Clean,
        detail: None,
        encoded_len: 0,
    };
    let decision = evaluate_retry(&state, &policy, &failure, RetrySafety::Safe);
    match decision {
        RetryDecision::Retry { state, .. } => {
            assert_eq!(state.remaining(), 0);
        }
        other => {
            assert_eq!(
                other,
                RetryDecision::Retry {
                    state: RetryState {
                        current_attempt: 2,
                        remaining: 0,
                        current_delay_ms: 0,
                    },
                    delay_ms: 0,
                }
            );
        }
    }

    let state_after = RetryState {
        current_attempt: 2,
        remaining: 0,
        current_delay_ms: 0,
    };
    let decision2 = evaluate_retry(&state_after, &policy, &failure, RetrySafety::Safe);
    assert_eq!(decision2, RetryDecision::Exhausted { max_attempts: 1 });
}

#[test]
fn all_retryable_failure_codes_are_retriable_with_safe() {
    let codes = [
        ActionFailureCode::Timeout,
        ActionFailureCode::RateLimited,
        ActionFailureCode::ResourceExhausted,
        ActionFailureCode::ExternalUnavailable,
        ActionFailureCode::Conflict,
    ];
    for code in codes {
        let failure = ActionFailure {
            code,
            retry_policy: VbRetryPolicy::Retryable,
            taint: Taint::Clean,
            detail: None,
            encoded_len: 0,
        };
        assert!(
            is_failure_retriable(&failure, RetrySafety::Safe),
            "expected {code:?} to be retriable"
        );
    }
}

#[test]
fn all_non_retryable_failure_codes_are_not_retriable() {
    let codes = [
        ActionFailureCode::Rejected,
        ActionFailureCode::InvalidInput,
        ActionFailureCode::PermissionDenied,
        ActionFailureCode::Unknown,
    ];
    for code in codes {
        let failure = ActionFailure {
            code,
            retry_policy: VbRetryPolicy::NonRetryable,
            taint: Taint::Clean,
            detail: None,
            encoded_len: 0,
        };
        assert!(
            !is_failure_retriable(&failure, RetrySafety::Safe),
            "expected {code:?} to not be retriable"
        );
    }
}

#[test]
fn retry_safety_unsafe_overrides_retryable_flag() {
    let failure = ActionFailure {
        code: ActionFailureCode::Timeout,
        retry_policy: VbRetryPolicy::Retryable,
        taint: Taint::Clean,
        detail: None,
        encoded_len: 0,
    };
    assert!(!is_failure_retriable(&failure, RetrySafety::Unsafe));
}

#[test]
fn retry_safety_safe_respects_retryable_flag_false() {
    let failure = ActionFailure {
        code: ActionFailureCode::Rejected,
        retry_policy: VbRetryPolicy::NonRetryable,
        taint: Taint::Clean,
        detail: None,
        encoded_len: 0,
    };
    assert!(!is_failure_retriable(&failure, RetrySafety::Safe));
}

#[test]
fn evaluate_retry_non_retriable_does_not_consume_attempt() -> proptest::test_runner::TestCaseResult
{
    let policy = RetryPolicy::new(3, 100, 1, DelayStrategy::Fixed)
        .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
    let state = RetryState {
        current_attempt: 1,
        remaining: 3,
        current_delay_ms: 0,
    };
    let failure = ActionFailure {
        code: ActionFailureCode::PermissionDenied,
        retry_policy: VbRetryPolicy::NonRetryable,
        taint: Taint::Clean,
        detail: None,
        encoded_len: 0,
    };
    let decision = evaluate_retry(&state, &policy, &failure, RetrySafety::Safe);
    proptest::prop_assert_eq!(decision, RetryDecision::NotRetriable);
    let retryable_failure = ActionFailure {
        code: ActionFailureCode::Timeout,
        retry_policy: VbRetryPolicy::Retryable,
        taint: Taint::Clean,
        detail: None,
        encoded_len: 0,
    };
    let decision2 = evaluate_retry(&state, &policy, &retryable_failure, RetrySafety::Safe);
    match decision2 {
        RetryDecision::Retry { state, .. } => {
            proptest::prop_assert_eq!(state.remaining(), 2);
        }
        other => {
            proptest::prop_assert_eq!(
                other,
                RetryDecision::Retry {
                    state: RetryState {
                        current_attempt: 2,
                        remaining: 2,
                        current_delay_ms: 100,
                    },
                    delay_ms: 100,
                }
            );
        }
    }
    Ok(())
}

#[test]
fn retry_on_failure_returns_error_on_corrupted_slot() -> proptest::test_runner::TestCaseResult {
    let mut frame = fresh_frame()?;
    let slot = SlotIdx::new(0);
    frame.write_slot(slot, SlotValue::Bool(false))?;

    let policy = RetryPolicy::new(3, 100, 1, DelayStrategy::Fixed)
        .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
    let failure = ActionFailure {
        code: ActionFailureCode::Timeout,
        retry_policy: VbRetryPolicy::Retryable,
        taint: Taint::Clean,
        detail: None,
        encoded_len: 0,
    };
    let result = retry_on_failure(&mut frame, slot, &policy, &failure, RetrySafety::Safe);
    proptest::prop_assert_eq!(
        result,
        Err(RetryPolicyError::InvalidRetrySlotType {
            expected: "number",
            found: "boolean",
        })
    );
    Ok(())
}

#[test]
fn retry_state_read_from_slot_returns_error_on_null() -> proptest::test_runner::TestCaseResult {
    let mut frame = fresh_frame()?;
    let slot = SlotIdx::new(0);
    frame.write_slot(slot, SlotValue::Null)?;
    let result = RetryState::read_from_slot(&frame, slot);
    proptest::prop_assert_eq!(
        result,
        Err(RetryPolicyError::InvalidRetrySlotType {
            expected: "number",
            found: "null",
        })
    );
    Ok(())
}

#[test]
fn retry_policy_error_equality_zero_max_attempts() {
    assert_eq!(
        RetryPolicyError::ZeroMaxAttempts,
        RetryPolicyError::ZeroMaxAttempts
    );
}

#[test]
fn retry_policy_error_equality_zero_backoff_multiplier() {
    assert_eq!(
        RetryPolicyError::ZeroBackoffMultiplier,
        RetryPolicyError::ZeroBackoffMultiplier
    );
}

#[test]
fn retry_policy_error_inequality_different_variants() {
    assert_ne!(
        RetryPolicyError::ZeroMaxAttempts,
        RetryPolicyError::ZeroBackoffMultiplier
    );
}

#[test]
fn retry_policy_error_debug_contains_variant_name() {
    let error = RetryPolicyError::ZeroMaxAttempts;
    let debug = format!("{error:?}");
    assert!(debug.contains("ZeroMaxAttempts"));
}

#[test]
fn delay_strategy_variants_are_distinct() {
    assert_ne!(DelayStrategy::None, DelayStrategy::Fixed);
    assert_ne!(DelayStrategy::Fixed, DelayStrategy::ExponentialBackoff);
    assert_ne!(DelayStrategy::None, DelayStrategy::ExponentialBackoff);
}

#[test]
fn full_exhaustion_marks_step_failed() -> proptest::test_runner::TestCaseResult {
    let policy = RetryPolicy::new(2, 50, 2, DelayStrategy::ExponentialBackoff)
        .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
    let mut frame = fresh_frame()?;
    let slot = SlotIdx::new(0);
    retry_start(&mut frame, &policy, slot)
        .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;

    let failure = ActionFailure {
        code: ActionFailureCode::Timeout,
        retry_policy: VbRetryPolicy::Retryable,
        taint: Taint::Clean,
        detail: None,
        encoded_len: 0,
    };

    let decision1 = retry_on_failure(&mut frame, slot, &policy, &failure, RetrySafety::Safe)
        .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
    match decision1 {
        RetryDecision::Retry { delay_ms, state } => {
            proptest::prop_assert_eq!(delay_ms, 50);
            proptest::prop_assert_eq!(state.remaining(), 1);
        }
        other => {
            proptest::prop_assert_eq!(
                other,
                RetryDecision::Retry {
                    state: RetryState {
                        current_attempt: 2,
                        remaining: 1,
                        current_delay_ms: 50,
                    },
                    delay_ms: 50,
                }
            );
        }
    }

    let decision2 = retry_on_failure(&mut frame, slot, &policy, &failure, RetrySafety::Safe)
        .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
    match decision2 {
        RetryDecision::Retry { delay_ms, state } => {
            proptest::prop_assert_eq!(delay_ms, 100);
            proptest::prop_assert_eq!(state.remaining(), 0);
        }
        other => {
            proptest::prop_assert_eq!(
                other,
                RetryDecision::Retry {
                    state: RetryState {
                        current_attempt: 3,
                        remaining: 0,
                        current_delay_ms: 100,
                    },
                    delay_ms: 100,
                }
            );
        }
    }

    let decision3 = retry_on_failure(&mut frame, slot, &policy, &failure, RetrySafety::Safe)
        .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
    proptest::prop_assert_eq!(decision3, RetryDecision::Exhausted { max_attempts: 2 });

    let error = exhaustion_error(2);
    proptest::prop_assert_eq!(error, CoreError::RepeatExhausted { max: 2 });
    Ok(())
}

#[test]
fn retry_policy_with_max_attempts_handles_boundary() -> proptest::test_runner::TestCaseResult {
    let policy = RetryPolicy::new(u16::MAX, 10, 1, DelayStrategy::None)
        .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
    let state = RetryState::from_policy(&policy);
    proptest::prop_assert_eq!(state.remaining(), u16::MAX);
    proptest::prop_assert!(!state.is_exhausted());

    let failure = ActionFailure {
        code: ActionFailureCode::Timeout,
        retry_policy: VbRetryPolicy::Retryable,
        taint: Taint::Clean,
        detail: None,
        encoded_len: 0,
    };
    let decision = evaluate_retry(&state, &policy, &failure, RetrySafety::Safe);
    match decision {
        RetryDecision::Retry { state, delay_ms } => {
            proptest::prop_assert_eq!(state.remaining(), u16::MAX - 1);
            proptest::prop_assert_eq!(delay_ms, 0);
        }
        other => {
            proptest::prop_assert_eq!(
                other,
                RetryDecision::Retry {
                    state: RetryState {
                        current_attempt: 2,
                        remaining: u16::MAX - 1,
                        current_delay_ms: 0,
                    },
                    delay_ms: 0,
                }
            );
        }
    }
    Ok(())
}

#[test]
fn retry_policy_with_none_strategy_succeeds() -> proptest::test_runner::TestCaseResult {
    let policy = RetryPolicy::new(5, 0, 1, DelayStrategy::None);
    proptest::prop_assert!(policy.is_ok());
    let policy =
        policy.map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
    proptest::prop_assert_eq!(policy.strategy(), DelayStrategy::None);
    Ok(())
}

#[test]
fn retry_policy_with_exponential_backoff_succeeds() -> proptest::test_runner::TestCaseResult {
    let policy = RetryPolicy::new(10, 200, 3, DelayStrategy::ExponentialBackoff);
    proptest::prop_assert!(policy.is_ok());
    let policy =
        policy.map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
    proptest::prop_assert_eq!(policy.backoff_multiplier(), 3);
    Ok(())
}

#[test]
fn compute_delay_exponential_with_zero_base_is_zero() -> proptest::test_runner::TestCaseResult {
    let policy = RetryPolicy::new(3, 0, 2, DelayStrategy::ExponentialBackoff)
        .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
    proptest::prop_assert_eq!(compute_delay(&policy, 1), 0);
    proptest::prop_assert_eq!(compute_delay(&policy, 5), 0);
    Ok(())
}

#[test]
fn compute_delay_exponential_with_multiplier_one_is_fixed() -> proptest::test_runner::TestCaseResult
{
    let policy = RetryPolicy::new(3, 100, 1, DelayStrategy::ExponentialBackoff)
        .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
    proptest::prop_assert_eq!(compute_delay(&policy, 1), 100);
    proptest::prop_assert_eq!(compute_delay(&policy, 2), 100);
    proptest::prop_assert_eq!(compute_delay(&policy, 3), 100);
    Ok(())
}

#[test]
fn compute_delay_exponential_zero_attempt_is_base() -> proptest::test_runner::TestCaseResult {
    let policy = RetryPolicy::new(3, 100, 2, DelayStrategy::ExponentialBackoff)
        .map_err(|error| proptest::test_runner::TestCaseError::fail(format!("{error:?}")))?;
    proptest::prop_assert_eq!(compute_delay(&policy, 0), 100);
    Ok(())
}

#[test]
fn compute_delay_exponential_u16_max_attempt_is_bounded_and_exact()
-> proptest::test_runner::TestCaseResult {
    let zero_base = RetryPolicy::new(u16::MAX, 0, 2, DelayStrategy::ExponentialBackoff)
        .map_err(|e| proptest::test_runner::TestCaseError::fail(format!("{e:?}")))?;
    proptest::prop_assert_eq!(compute_delay(&zero_base, u16::MAX), 0);

    let unit_mult = RetryPolicy::new(u16::MAX, 250, 1, DelayStrategy::ExponentialBackoff)
        .map_err(|e| proptest::test_runner::TestCaseError::fail(format!("{e:?}")))?;
    proptest::prop_assert_eq!(compute_delay(&unit_mult, u16::MAX), 250);

    let doubling = RetryPolicy::new(u16::MAX, 1, 2, DelayStrategy::ExponentialBackoff)
        .map_err(|e| proptest::test_runner::TestCaseError::fail(format!("{e:?}")))?;
    proptest::prop_assert_eq!(compute_delay(&doubling, u16::MAX), u32::MAX);
    Ok(())
}
