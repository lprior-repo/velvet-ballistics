#![forbid(unsafe_code)]

use vb_core::action::{ActionFailure, RetrySafety};

pub fn is_failure_retriable(failure: &ActionFailure, retry_safety: RetrySafety) -> bool {
    match retry_safety {
        RetrySafety::Unsafe => false,
        RetrySafety::Safe | RetrySafety::KeyRequired => {
            failure.retry_policy == vb_core::action::RetryPolicy::Retryable
        }
        #[allow(unreachable_code)]
        _ => false,
    }
}

#[cfg(test)]
#[path = "retry/tests.rs"]
mod tests;
