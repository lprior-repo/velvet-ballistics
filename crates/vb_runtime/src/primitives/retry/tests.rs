use super::*;
use vb_core::action::{ActionFailureCode, RetryPolicy as VbRetryPolicy};
use vb_core::value::Taint;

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
