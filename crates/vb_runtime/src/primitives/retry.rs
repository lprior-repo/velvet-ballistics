#![forbid(unsafe_code)]

use vb_core::action::{ActionFailure, RetrySafety};

pub fn is_failure_retriable(failure: &ActionFailure, retry_safety: RetrySafety) -> bool {
    crate::engine::step_route::retry(
        matches!(retry_safety, RetrySafety::Safe | RetrySafety::KeyRequired),
        failure.retry_policy == vb_core::action::RetryPolicy::Retryable,
    )
}

#[cfg(test)]
#[path = "retry/tests.rs"]
mod tests;
