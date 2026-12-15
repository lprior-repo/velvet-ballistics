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
fn fast_forward_cursor_rejects_inconsistent_cursor() {
    let policy = RetryPolicy {
        max_attempts: 2,
        base_delay_ms: 0,
        exponential_backoff: false,
    };
    let inconsistent_cursor = RetryCursor {
        attempt: 2,
        remaining: 2,
        delay_ms: 0,
        exhausted: false,
    };
    let result = policy.fast_forward_cursor(MAX_INTERVAL_MS, inconsistent_cursor, 1);
    assert!(
        matches!(result, Err(RetryPolicyMathError::InconsistentCursor)),
        "expected Err(InconsistentCursor), got {:?}",
        result
    );
}

#[test]
fn cursors_yield_one_cursor_per_attempt() -> proptest::test_runner::TestCaseResult {
    let policy = RetryPolicy {
        max_attempts: 3,
        base_delay_ms: 100,
        exponential_backoff: false,
    };
    let cursors: Vec<_> = policy.cursors(MAX_INTERVAL_MS)?.collect();
    proptest::prop_assert_eq!(cursors.len(), 3);
    proptest::prop_assert_eq!(
        cursors
            .iter()
            .map(|cursor| cursor.attempt)
            .collect::<Vec<_>>(),
        vec![1, 2, 3]
    );
    proptest::prop_assert_eq!(
        cursors
            .iter()
            .map(|cursor| cursor.delay_ms)
            .collect::<Vec<_>>(),
        vec![0, 100, 100]
    );
    Ok(())
}

#[test]
fn cursors_apply_exponential_backoff() -> proptest::test_runner::TestCaseResult {
    let policy = RetryPolicy {
        max_attempts: 4,
        base_delay_ms: 100,
        exponential_backoff: true,
    };
    let delays: Vec<_> = policy
        .cursors(MAX_INTERVAL_MS)?
        .map(|cursor| cursor.delay_ms)
        .collect();
    proptest::prop_assert_eq!(delays, vec![0, 100, 200, 400]);
    Ok(())
}

#[test]
fn cursors_clamp_delays_to_max_interval() -> proptest::test_runner::TestCaseResult {
    let policy = RetryPolicy {
        max_attempts: 5,
        base_delay_ms: 100,
        exponential_backoff: true,
    };
    let cursors: Vec<_> = policy.cursors(250)?.collect();
    proptest::prop_assert_eq!(
        cursors.len(),
        usize::from(policy.max_attempts),
        "clamping must not change the attempt count"
    );
    proptest::prop_assert!(
        cursors.iter().all(|cursor| cursor.delay_ms <= 250),
        "cursor delay exceeded the interval cap: {cursors:?}"
    );
    proptest::prop_assert_eq!(
        cursors
            .iter()
            .map(|cursor| cursor.attempt)
            .collect::<Vec<_>>(),
        vec![1, 2, 3, 4, 5],
        "clamping must not skip or duplicate attempts"
    );
    Ok(())
}

#[test]
fn cursors_reject_zero_attempts() {
    let policy = RetryPolicy {
        max_attempts: 0,
        base_delay_ms: 0,
        exponential_backoff: false,
    };
    let result = policy.cursors(MAX_INTERVAL_MS);
    assert!(
        matches!(result, Err(RetryPolicyMathError::ZeroMaxAttempts)),
        "expected Err(ZeroMaxAttempts), got {:?}",
        result
    );
}

#[test]
fn cursors_size_hint_is_exact() -> proptest::test_runner::TestCaseResult {
    let policy = RetryPolicy {
        max_attempts: 3,
        base_delay_ms: 10,
        exponential_backoff: false,
    };
    let mut iter = policy.cursors(MAX_INTERVAL_MS)?;
    proptest::prop_assert_eq!(iter.len(), iter.clone().count());
    proptest::prop_assert_eq!(iter.size_hint(), (iter.len(), Some(iter.len())));
    proptest::prop_assert_eq!(iter.len(), 3);
    let _first = iter.next();
    proptest::prop_assert_eq!(iter.len(), 2);
    let _second = iter.next();
    let _third = iter.next();
    proptest::prop_assert_eq!(iter.len(), 0);
    proptest::prop_assert!(iter.next().is_none());
    Ok(())
}

#[test]
fn jittered_delay_stays_within_base_delay() -> proptest::test_runner::TestCaseResult {
    let policy = RetryPolicy {
        max_attempts: 4,
        base_delay_ms: 1_000,
        exponential_backoff: true,
    };
    let mut rng = rand::rng();
    let mut saw_nonzero = false;
    for attempt in 1..=4 {
        let base = policy.delay_for_attempt(MAX_INTERVAL_MS, attempt)?;
        for _ in 0..64 {
            let jittered = policy.jittered_delay_for_attempt(MAX_INTERVAL_MS, attempt, &mut rng)?;
            proptest::prop_assert!(
                jittered < base || base == 0,
                "jittered delay {jittered} not below base {base}"
            );
            saw_nonzero = saw_nonzero || jittered > 0;
        }
    }
    proptest::prop_assert!(saw_nonzero, "jitter returned zero for every draw");
    Ok(())
}

#[test]
fn jittered_delay_with_zero_base_stays_zero() -> proptest::test_runner::TestCaseResult {
    let policy = RetryPolicy {
        max_attempts: 2,
        base_delay_ms: 0,
        exponential_backoff: false,
    };
    let mut rng = rand::rng();
    proptest::prop_assert_eq!(
        policy.jittered_delay_for_attempt(MAX_INTERVAL_MS, 1, &mut rng)?,
        0
    );
    Ok(())
}

#[test]
fn jittered_next_cursor_preserves_attempt_identity() -> proptest::test_runner::TestCaseResult {
    let policy = RetryPolicy {
        max_attempts: 3,
        base_delay_ms: 500,
        exponential_backoff: false,
    };
    let mut rng = rand::rng();
    let initial = policy.initial_cursor()?;
    let next = policy.jittered_next_cursor(MAX_INTERVAL_MS, initial, &mut rng)?;
    proptest::prop_assert_eq!(next.attempt, 2);
    proptest::prop_assert_eq!(next.remaining, 2);
    proptest::prop_assert!(next.delay_ms < 500);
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

#[test]
fn exponential_cursors_preserve_exact_len_when_base_exceeds_max_interval()
-> proptest::test_runner::TestCaseResult {
    let policy = RetryPolicy {
        max_attempts: 4,
        base_delay_ms: 500,
        exponential_backoff: true,
    };
    let iter = policy.cursors(100)?;
    proptest::prop_assert_eq!(iter.len(), 4);
    let cursors: Vec<_> = iter.collect();
    proptest::prop_assert_eq!(cursors.len(), 4);
    proptest::prop_assert_eq!(
        cursors
            .iter()
            .map(|cursor| (cursor.attempt, cursor.delay_ms))
            .collect::<Vec<_>>(),
        vec![(1, 0), (2, 100), (3, 100), (4, 100)]
    );
    Ok(())
}

#[test]
fn fast_forward_cursor_validates_on_zero_count_and_exhausted() {
    let policy = RetryPolicy {
        max_attempts: 2,
        base_delay_ms: 50,
        exponential_backoff: false,
    };
    let inconsistent = RetryCursor {
        attempt: 2,
        remaining: 2,
        delay_ms: 0,
        exhausted: false,
    };
    assert_eq!(
        policy.fast_forward_cursor(100, inconsistent, 0),
        Err(RetryPolicyMathError::InconsistentCursor),
    );

    let bad_exhausted_delay = RetryCursor {
        attempt: 2,
        remaining: 0,
        delay_ms: 101,
        exhausted: true,
    };
    assert_eq!(
        policy.fast_forward_cursor(100, bad_exhausted_delay, 2),
        Err(RetryPolicyMathError::CursorDelayExceeded),
    );

    let bad_exhausted_remaining = RetryCursor {
        attempt: 2,
        remaining: 3,
        delay_ms: 0,
        exhausted: true,
    };
    assert_eq!(
        policy.fast_forward_cursor(100, bad_exhausted_remaining, 1),
        Err(RetryPolicyMathError::RemainingExceeded),
    );
}
