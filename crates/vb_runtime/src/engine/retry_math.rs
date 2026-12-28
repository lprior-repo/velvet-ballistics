#![forbid(unsafe_code)]

use crate::action::dispatch_guard;
use crate::engine::types::RetryPolicy;

#[path = "retry_math/backoff.rs"]
mod backoff;
use backoff::Tries;
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RetryCursor {
    pub attempt: u16,
    pub remaining: u16,
    pub delay_ms: u64,
    pub exhausted: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum RetryPolicyMathError {
    #[error("retry max_attempts must be nonzero")]
    ZeroMaxAttempts,
    #[error("retry attempt must be one-based")]
    ZeroAttempt,
    #[error("retry attempt exceeded max_attempts")]
    AttemptExceeded,
    #[error("retry cursor delay exceeded max interval")]
    CursorDelayExceeded,
    #[error("retry cursor remaining exceeded max_attempts")]
    RemainingExceeded,
    #[error("retry cursor attempt/remaining window exceeds max_attempts")]
    InconsistentCursor,
}

impl RetryPolicy {
    pub fn delay_for_attempt(
        self,
        max_interval_ms: u64,
        attempt: u16,
    ) -> Result<u64, RetryPolicyMathError> {
        self.validate_attempt(attempt)?;
        Ok(self.delay_after_valid_attempt(max_interval_ms, attempt))
    }

    pub const fn initial_cursor(self) -> Result<RetryCursor, RetryPolicyMathError> {
        if !dispatch_guard::another(0, self.max_attempts) {
            return Err(RetryPolicyMathError::ZeroMaxAttempts);
        }
        Ok(RetryCursor {
            attempt: 1,
            remaining: self.max_attempts,
            delay_ms: 0,
            exhausted: false,
        })
    }

    pub fn next_cursor(
        self,
        max_interval_ms: u64,
        cursor: RetryCursor,
    ) -> Result<RetryCursor, RetryPolicyMathError> {
        self.validate_cursor(max_interval_ms, cursor)?;
        let next = backoff::next_try(cursor.attempt, cursor.remaining);
        let Some((attempt, remaining)) = next.filter(|_| !cursor.exhausted) else {
            return Ok(RetryCursor {
                remaining: 0,
                exhausted: true,
                ..cursor
            });
        };
        self.validate_attempt(attempt)?;
        Ok(RetryCursor {
            attempt,
            remaining,
            delay_ms: self.delay_after_valid_attempt(max_interval_ms, cursor.attempt),
            exhausted: false,
        })
    }

    const fn validate_attempt(self, attempt: u16) -> Result<u16, RetryPolicyMathError> {
        if attempt == 0 {
            return Err(RetryPolicyMathError::ZeroAttempt);
        }
        if dispatch_guard::another(self.max_attempts, attempt) {
            return Err(RetryPolicyMathError::AttemptExceeded);
        }
        Ok(attempt)
    }

    const fn validate_cursor(
        self,
        max_interval_ms: u64,
        cursor: RetryCursor,
    ) -> Result<RetryCursor, RetryPolicyMathError> {
        if cursor.delay_ms > max_interval_ms {
            return Err(RetryPolicyMathError::CursorDelayExceeded);
        }
        if cursor.remaining > self.max_attempts {
            return Err(RetryPolicyMathError::RemainingExceeded);
        }
        if cursor.exhausted {
            return Ok(cursor);
        }
        match backoff::tries(cursor.attempt, cursor.remaining, self.max_attempts) {
            Tries::Valid => Ok(cursor),
            Tries::TooManyLeft => Err(RetryPolicyMathError::RemainingExceeded),
            Tries::Inconsistent => Err(RetryPolicyMathError::InconsistentCursor),
            Tries::NoAttempt => Err(RetryPolicyMathError::ZeroAttempt),
        }
    }

    fn delay_after_valid_attempt(self, max_interval_ms: u64, attempt: u16) -> u64 {
        let clamped_base = self.base_delay_ms.min(max_interval_ms);
        if !self.exponential_backoff {
            return clamped_base;
        }
        (1..attempt).fold(clamped_base, |delay, _| {
            backoff::doubled(delay, max_interval_ms)
        })
    }
}

#[cfg(test)]
#[path = "retry_math/tests.rs"]
mod tests;
