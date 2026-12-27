#![cfg(kani)]
#![forbid(unsafe_code)]

use crate::engine::{RetryCursor, RetryPolicy, RetryPolicyLimits, RetryPolicyMathError};

// Retain the original ten-attempt policy limit. validate_against rejects
// larger policies. The doubling loop visits at most nine delays and exits
// on the tenth guard. The single fast-forward step has a smaller bound.
#[kani::proof]
#[kani::unwind(10)]
fn kani_retry_cursor_bounds() {
    let policy = RetryPolicy {
        max_attempts: kani::any(),
        base_delay_ms: kani::any(),
        exponential_backoff: kani::any(),
    };
    let limits = RetryPolicyLimits {
        max_attempts: 10,
        max_interval_ms: u64::MAX,
    };
    if policy.validate_against(limits).is_err() {
        assert!(policy.max_attempts == 0 || policy.max_attempts > 10);
        return;
    }
    assert!((1..=10).contains(&policy.max_attempts));
    let Ok(initial) = policy.initial_cursor() else {
        panic!("validated attempts")
    };
    assert_eq!(
        initial,
        RetryCursor {
            attempt: 1,
            remaining: policy.max_attempts,
            delay_ms: 0,
            exhausted: false
        }
    );
    let max_interval = kani::any();
    let cursor = RetryCursor {
        attempt: kani::any(),
        remaining: kani::any(),
        delay_ms: kani::any(),
        exhausted: kani::any(),
    };
    let next = policy.next_cursor(max_interval, cursor);
    let valid = cursor.delay_ms <= max_interval
        && cursor.remaining <= policy.max_attempts
        && (cursor.exhausted
            || (cursor.attempt > 0
                && cursor.remaining > 0
                && u32::from(cursor.attempt) + u32::from(cursor.remaining)
                    <= u32::from(policy.max_attempts) + 1));
    assert_eq!(next.is_ok(), valid);
    match next {
        Ok(next) => {
            assert_eq!(next.exhausted, next.remaining == 0);
            assert_eq!(next.exhausted, cursor.exhausted || cursor.remaining == 1);
            assert!(next.delay_ms <= max_interval);
            if !next.exhausted {
                assert_eq!(next.attempt, cursor.attempt + 1);
                assert!(next.attempt <= policy.max_attempts);
                assert_eq!(next.remaining, cursor.remaining - 1);
                assert_eq!(
                    policy.fast_forward_cursor(max_interval, cursor, 1),
                    Ok(next)
                );
            }
        }
        Err(
            RetryPolicyMathError::InconsistentCursor
            | RetryPolicyMathError::CursorDelayExceeded
            | RetryPolicyMathError::RemainingExceeded
            | RetryPolicyMathError::ZeroAttempt,
        ) => {}
        Err(_) => panic!("unexpected cursor validation error"),
    }
    let attempt = kani::any();
    let delay = policy.delay_for_attempt(max_interval, attempt);
    assert_eq!(delay.is_ok(), (1..=policy.max_attempts).contains(&attempt));
    if let Ok(delay) = delay {
        assert!(delay <= max_interval);
    }
    assert!(policy.delay_for_attempt(max_interval, 0).is_err());
    assert!(
        policy
            .delay_for_attempt(max_interval, policy.max_attempts + 1)
            .is_err()
    );
}
