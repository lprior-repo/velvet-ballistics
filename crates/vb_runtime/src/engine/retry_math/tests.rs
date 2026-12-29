use super::{RetryCursor, RetryPolicy, RetryPolicyMathError};

const MAX_INTERVAL_MS: u64 = u64::MAX;

#[test]
fn next_cursor_rejects_cursor_whose_window_exceeds_max_attempts()
-> proptest::test_runner::TestCaseResult {
    let policy = RetryPolicy {
        max_attempts: 3,
        base_delay_ms: 0,
        exponential_backoff: false,
    };
    let inconsistent_cursor = RetryCursor {
        attempt: 3,
        remaining: 2,
        delay_ms: 0,
        exhausted: false,
    };
    match policy.next_cursor(MAX_INTERVAL_MS, inconsistent_cursor) {
        Err(RetryPolicyMathError::InconsistentCursor) => {}
        other => {
            return Err(proptest::test_runner::TestCaseError::fail(format!(
                "expected Err(InconsistentCursor), got {:?}",
                other
            )));
        }
    }
    Ok(())
}

#[test]
fn next_cursor_at_u16_max_does_not_duplicate_attempt() {
    let policy = RetryPolicy {
        max_attempts: u16::MAX,
        base_delay_ms: 0,
        exponential_backoff: false,
    };
    let boundary_cursor = RetryCursor {
        attempt: u16::MAX,
        remaining: 2,
        delay_ms: 0,
        exhausted: false,
    };
    let result = policy.next_cursor(MAX_INTERVAL_MS, boundary_cursor);
    assert!(
        matches!(result, Err(RetryPolicyMathError::InconsistentCursor)),
        "expected Err(InconsistentCursor), got {:?}",
        result
    );
}

#[test]
fn next_cursor_rejects_non_exhausted_with_zero_remaining() {
    let policy = RetryPolicy::DEFAULT;
    let inconsistent_cursor = RetryCursor {
        attempt: 1,
        remaining: 0,
        delay_ms: 0,
        exhausted: false,
    };
    let result = policy.next_cursor(MAX_INTERVAL_MS, inconsistent_cursor);
    assert!(
        matches!(result, Err(RetryPolicyMathError::InconsistentCursor)),
        "expected Err(InconsistentCursor), got {:?}",
        result
    );
}

#[test]
fn next_cursor_advances_consistent_cursor_by_one() -> proptest::test_runner::TestCaseResult {
    let policy = RetryPolicy::DEFAULT;
    let cursor = policy.initial_cursor()?;
    let advanced = policy.next_cursor(MAX_INTERVAL_MS, cursor)?;
    proptest::prop_assert_eq!(advanced.attempt, 2);
    proptest::prop_assert_eq!(advanced.remaining, 2);
    proptest::prop_assert!(!advanced.exhausted);
    Ok(())
}

#[test]
fn initial_cursor_rejects_zero_max_attempts() {
    let policy = RetryPolicy {
        max_attempts: 0,
        base_delay_ms: 0,
        exponential_backoff: false,
    };
    assert_eq!(
        policy.initial_cursor(),
        Err(RetryPolicyMathError::ZeroMaxAttempts),
    );
}

#[test]
fn initial_cursor_default_policy_is_not_exhausted() -> proptest::test_runner::TestCaseResult {
    let cursor = RetryPolicy::DEFAULT.initial_cursor()?;
    proptest::prop_assert_eq!(cursor.attempt, 1);
    proptest::prop_assert_eq!(cursor.remaining, 3);
    proptest::prop_assert_eq!(cursor.delay_ms, 0);
    proptest::prop_assert!(!cursor.exhausted);
    Ok(())
}

#[test]
fn initial_cursor_never_policy_is_not_exhausted() -> proptest::test_runner::TestCaseResult {
    let cursor = RetryPolicy::NEVER.initial_cursor()?;
    proptest::prop_assert_eq!(cursor.attempt, 1);
    proptest::prop_assert_eq!(cursor.remaining, 1);
    proptest::prop_assert_eq!(cursor.delay_ms, 0);
    proptest::prop_assert!(!cursor.exhausted);
    Ok(())
}

#[test]
fn exponential_delay_clamps_first_attempt_to_max_interval() -> proptest::test_runner::TestCaseResult
{
    let policy = RetryPolicy {
        max_attempts: 4,
        base_delay_ms: 500,
        exponential_backoff: true,
    };
    proptest::prop_assert_eq!(policy.delay_for_attempt(100, 1)?, 100);
    proptest::prop_assert_eq!(policy.delay_for_attempt(100, 2)?, 100);
    proptest::prop_assert_eq!(policy.delay_for_attempt(0, 1)?, 0);
    Ok(())
}

proptest::proptest! {
    #[test]
    fn retry_delay_closed_form(base: u64, cap: u64, attempt in 1_u16..=64, exponential: bool) {
        let policy = RetryPolicy { max_attempts: 64, base_delay_ms: base, exponential_backoff: exponential };
        let factor = if exponential { 1_u128 << (attempt - 1) } else { 1 };
        let expected = (u128::from(base) * factor).min(u128::from(cap));
        proptest::prop_assert_eq!(u128::from(policy.delay_after_valid_attempt(cap, attempt)), expected);
    }
}

include!("backoff_boundaries.rs");
